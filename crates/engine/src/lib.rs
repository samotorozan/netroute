//! NetRoute engine: runs sing-box and reconciles the system with the settings.
//!
//! [`plan`], [`stats`] and [`shared::build_state`] decide (pure, tested);
//! the engine applies the decisions on Windows and serves the UI over IPC.

pub mod api;
pub mod plan;
pub mod shared;
pub mod stats;
pub mod valve_list;

#[cfg(windows)]
mod engine;
#[cfg(windows)]
pub use engine::{API_LISTEN, Autostart, Engine, EngineOptions};
