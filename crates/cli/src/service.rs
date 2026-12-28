//! The `NetRoute` Windows service: install/uninstall/start and the SCM entry point.

use netroute_engine::Autostart;
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;
use windows_service::service::{
    Service, ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode,
    ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_service::{define_windows_service, service_dispatcher};

pub const SERVICE_NAME: &str = "NetRoute";

fn manager(access: ServiceManagerAccess) -> Result<ServiceManager, String> {
    ServiceManager::local_computer(None::<&str>, access)
        .map_err(|e| format!("service manager: {e}"))
}

/// Service control through the SCM. Changing the service needs administrator rights.
#[derive(Default)]
pub struct ScmAutostart {
    /// Allow a service that runs from a folder other users can write to (development only).
    pub allow_any_path: bool,
}

/// Default service DACL plus start/stop (RP/WP) for interactive users, so the
/// unprivileged app can start the service without a UAC prompt.
const SERVICE_SDDL: &str = "D:(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;SY)(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;CCLCSWRPWPLOCRRC;;;IU)";

fn service_info(exe: PathBuf, start_type: ServiceStartType) -> ServiceInfo {
    ServiceInfo {
        name: SERVICE_NAME.into(),
        display_name: "NetRoute".into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type,
        error_control: ServiceErrorControl::Normal,
        executable_path: exe,
        launch_arguments: vec!["service".into(), "run".into()],
        dependencies: vec![],
        account_name: None, // LocalSystem
        account_password: None,
    }
}

impl ScmAutostart {
    /// Installs the service, or updates the one that is there.
    fn configure(&self, start_type: ServiceStartType) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        // The service runs as LocalSystem: whoever can replace its exe owns the PC.
        if !self.allow_any_path && !netroute_win::security::in_program_files(&exe) {
            return Err(format!(
                "the service can only be installed from Program Files, not {}",
                exe.display()
            ));
        }
        let info = service_info(exe, start_type);
        if self.installed() {
            return open(ServiceAccess::CHANGE_CONFIG)?
                .change_config(&info)
                .map_err(|e| format!("changing the service: {e}"));
        }
        let m = manager(ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE)?;
        let s = m
            .create_service(&info, ServiceAccess::CHANGE_CONFIG)
            .map_err(|e| format!("creating the service: {e}"))?;
        let _ = s.set_description("Per-app network routing (games over mobile data)");
        let out = std::process::Command::new("sc.exe")
            .args(["sdset", SERVICE_NAME, SERVICE_SDDL])
            .output()
            .map_err(|e| format!("sc sdset: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "sc sdset failed: {}",
                String::from_utf8_lossy(&out.stdout).trim()
            ));
        }
        Ok(())
    }

    pub fn installed(&self) -> bool {
        open(ServiceAccess::QUERY_STATUS).is_ok()
    }

    pub fn uninstall(&self) -> Result<(), String> {
        open(ServiceAccess::DELETE)?
            .delete()
            .map_err(|e| format!("deleting the service: {e}"))
    }
}

fn open(access: ServiceAccess) -> Result<Service, String> {
    manager(ServiceManagerAccess::CONNECT)?
        .open_service(SERVICE_NAME, access)
        .map_err(|e| format!("opening the service: {e}"))
}

impl Autostart for ScmAutostart {
    fn enabled(&self) -> bool {
        netroute_win::process::service_start_type(SERVICE_NAME)
            == Some(ServiceStartType::AutoStart.to_raw())
    }

    fn enable(&self) -> Result<(), String> {
        self.configure(ServiceStartType::AutoStart)
    }

    fn disable(&self) -> Result<(), String> {
        if !self.installed() {
            return Ok(());
        }
        self.configure(ServiceStartType::OnDemand)
    }

    fn start(&self) -> Result<(), String> {
        open(ServiceAccess::START)?
            .start::<&str>(&[])
            .map_err(|e| format!("starting the service: {e}"))
    }
}

/// Stops the running service and waits a little for it.
pub fn stop() -> Result<(), String> {
    let s = open(ServiceAccess::STOP | ServiceAccess::QUERY_STATUS)?;
    if s.query_status().map_err(|e| e.to_string())?.current_state != ServiceState::Stopped {
        s.stop().map_err(|e| format!("stopping the service: {e}"))?;
        for _ in 0..50 {
            if s.query_status().map_err(|e| e.to_string())?.current_state == ServiceState::Stopped {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    Ok(())
}

define_windows_service!(ffi_service_main, service_main);

/// Called by `netroute service run`; blocks until the SCM stops the service.
pub fn dispatch() -> Result<(), String> {
    service_dispatcher::start(SERVICE_NAME, ffi_service_main).map_err(|e| e.to_string())
}

fn service_main(_args: Vec<OsString>) {
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = stop.clone();
    let handler = move |control| match control {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    };
    let Ok(status) = service_control_handler::register(SERVICE_NAME, handler) else {
        return;
    };
    let set = |state, code| {
        let _ = status.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: if state == ServiceState::Running {
                ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
            } else {
                ServiceControlAccept::empty()
            },
            exit_code: ServiceExitCode::Win32(code),
            checkpoint: 0,
            wait_hint: Duration::from_secs(10),
            process_id: None,
        });
    };
    set(ServiceState::Running, 0);
    let code = match crate::start_engine(netroute_ipc::Mode::Service, None, stop) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e:#}");
            1
        }
    };
    set(ServiceState::Stopped, code);
}
