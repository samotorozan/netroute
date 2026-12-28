//! Platform-independent NetRoute logic.
//!
//! Nothing here touches the OS: the Windows crate gathers facts (adapters, counters),
//! this crate decides what to do with them and renders the sing-box files.

pub mod adapters;
pub mod settings;
pub mod singbox;
pub mod store;
pub mod usage;
pub mod valve;

pub use adapters::{Adapter, AdapterKind, Resolved, resolve};
pub use settings::{AppRule, Settings, Target};
