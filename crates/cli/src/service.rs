//! The `NetRoute` Windows service: install/uninstall/start and the SCM entry point.

use netroute_engine::Autostart;
use std::ffi::OsString;
use std::time::Duration;
use windows_service::service::{
    ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode,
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

/// Service control through the SCM. Installing needs administrator rights.
pub struct ScmAutostart;

impl Autostart for ScmAutostart {
    fn installed(&self) -> bool {
        manager(ServiceManagerAccess::CONNECT)
            .and_then(|m| {
                m.open_service(SERVICE_NAME, ServiceAccess::QUERY_STATUS)
                    .map_err(|e| e.to_string())
            })
            .is_ok()
    }

    fn install(&self) -> Result<(), String> {
        if self.installed() {
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let m = manager(ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE)?;
        let info = ServiceInfo {
            name: SERVICE_NAME.into(),
            display_name: "NetRoute".into(),
            service_type: ServiceType::OWN_PROCESS,
            start_type: ServiceStartType::AutoStart,
            error_control: ServiceErrorControl::Normal,
            executable_path: exe,
            launch_arguments: vec!["service".into(), "run".into()],
            dependencies: vec![],
            account_name: None, // LocalSystem
            account_password: None,
        };
        let s = m
            .create_service(&info, ServiceAccess::CHANGE_CONFIG)
            .map_err(|e| format!("creating the service: {e}"))?;
        let _ = s.set_description("Per-app network routing (games over mobile data)");
        // Default service DACL plus start/stop (RP/WP) for interactive users, so the
        // unprivileged app can start the service without a UAC prompt.
        let sddl = "D:(A;;CCLCSWRPWPDTLOCRRC;;;SY)(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;CCLCSWRPWPLOCRRC;;;IU)";
        let out = std::process::Command::new("sc.exe")
            .args(["sdset", SERVICE_NAME, sddl])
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

    fn uninstall(&self) -> Result<(), String> {
        let m = manager(ServiceManagerAccess::CONNECT)?;
        let s = m
            .open_service(SERVICE_NAME, ServiceAccess::DELETE)
            .map_err(|e| format!("opening the service: {e}"))?;
        s.delete().map_err(|e| format!("deleting the service: {e}"))
    }

    fn start(&self) -> Result<(), String> {
        let m = manager(ServiceManagerAccess::CONNECT)?;
        let s = m
            .open_service(SERVICE_NAME, ServiceAccess::START)
            .map_err(|e| format!("opening the service: {e}"))?;
        s.start::<&str>(&[])
            .map_err(|e| format!("starting the service: {e}"))
    }
}

/// Stops the running service and waits a little for it.
pub fn stop() -> Result<(), String> {
    let m = manager(ServiceManagerAccess::CONNECT)?;
    let s = m
        .open_service(
            SERVICE_NAME,
            ServiceAccess::STOP | ServiceAccess::QUERY_STATUS,
        )
        .map_err(|e| format!("opening the service: {e}"))?;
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
