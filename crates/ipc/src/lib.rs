//! Protocol between the NetRoute UI and the engine.
//!
//! One JSON object per line over `\\.\pipe\netroute`:
//! request `{"id":1,"method":"set_target","params":{...}}`,
//! reply `{"id":1,"result":...}` or `{"id":1,"error":"..."}`.

pub mod client;
#[cfg(windows)]
pub mod server;

use netroute_core::Target;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PIPE_NAME: &str = r"\\.\pipe\netroute";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "snake_case")]
pub enum Request {
    GetState,
    SetEnabled {
        enabled: bool,
    },
    SetTarget {
        exe: String,
        target: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    RemoveApp {
        exe: String,
    },
    SetAutostart {
        enabled: bool,
    },
    /// Stop routing (the service or host exits).
    Stop,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub id: u64,
    #[serde(flatten)]
    pub request: Request,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Handles requests on the engine side.
pub trait Handler: Send + Sync + 'static {
    fn handle(&self, request: Request) -> Result<Value, String>;
}

// ---------- state sent to the UI (camelCase to match the TypeScript types) ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Windows service (starts with Windows, no UAC).
    Service,
    /// Elevated process started by the app.
    Host,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkState {
    /// `home` or `mobile`.
    pub id: Target,
    /// Adapter aliases in use, primary first; empty when none is up.
    pub adapters: Vec<String>,
    pub description: String,
    /// `ethernet`, `wifi`, `tether` or `other`.
    pub kind: String,
    pub up: bool,
    pub ping_ms: Option<u32>,
    pub jitter_ms: Option<f32>,
    pub loss_pct: f32,
    pub down_bps: u64,
    pub up_bps: u64,
    pub ping_history: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub exe: String,
    pub name: String,
    pub target: Target,
    pub running: bool,
    pub connections: u32,
    pub down_bps: u64,
    pub up_bps: u64,
    pub valve_bypass: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub today_bytes: u64,
    pub month_bytes: u64,
}

/// Something the user should know. The app has the texts, in its own language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemCode {
    /// No home internet adapter is connected.
    NoHome,
    /// sing-box did not start; the engine retries.
    SingboxFailed,
    /// Anything else; see the detail.
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    pub code: ProblemCode,
    /// Technical detail, in English.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub mode: Mode,
    pub enabled: bool,
    pub autostart: bool,
    /// Last engine error worth showing (e.g. sing-box failed to start).
    pub problem: Option<Problem>,
    pub networks: Vec<NetworkState>,
    pub apps: Vec<AppState>,
    pub mobile_usage: Usage,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_wire_format() {
        let e = Envelope {
            id: 7,
            request: Request::SetTarget {
                exe: "Discord.exe".into(),
                target: Target::Mobile,
                name: None,
            },
        };
        let text = serde_json::to_string(&e).expect("ser");
        assert_eq!(
            text,
            r#"{"id":7,"method":"set_target","params":{"exe":"Discord.exe","target":"mobile"}}"#
        );
        assert_eq!(serde_json::from_str::<Envelope>(&text).expect("de"), e);

        let g: Envelope = serde_json::from_str(r#"{"id":1,"method":"get_state"}"#).expect("de");
        assert_eq!(g.request, Request::GetState);
    }

    #[test]
    fn state_is_camel_case() {
        let s = State {
            mode: Mode::Host,
            enabled: true,
            autostart: false,
            problem: Some(Problem {
                code: ProblemCode::NoHome,
                detail: None,
            }),
            networks: vec![],
            apps: vec![],
            mobile_usage: Usage::default(),
        };
        let v = serde_json::to_value(&s).expect("ser");
        assert!(v.get("mobileUsage").is_some() && v["mode"] == "host");
        assert_eq!(v["problem"], serde_json::json!({ "code": "no_home" }));
    }
}
