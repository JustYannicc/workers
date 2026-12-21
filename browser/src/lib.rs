//! Library surface for the `browser` worker: interactive Chromium sessions
//! on the iii bus, plus the native `browser::*` HTML-parsing
//! surface. The binary (`src/main.rs`) is a thin boot sequence; everything
//! testable lives here.

pub mod chromium;
pub mod chromium_launcher;
pub mod config;
pub mod configuration;
#[cfg(target_os = "linux")]
pub(crate) mod confined_launch;
pub mod deadline;
pub mod events;
pub mod functions;
pub(crate) mod host_exception;
pub mod judge;
pub mod logging;
pub mod manifest;
pub mod native_ui;
pub mod network_confinement;
pub mod network_filter;
pub(crate) mod network_forwarder;
pub mod obscura;
pub mod scrapling;
pub(crate) mod scratch;
pub mod session;
pub mod snapshot;
pub mod ssrf;
pub mod ui;
