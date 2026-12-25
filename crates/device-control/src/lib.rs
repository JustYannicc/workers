//! What the workers that drive a screen a person can touch share: who has
//! [`control`] of it, and input as [`steps`] that stop when control changes
//! hands. It knows no device: commands are JSON for the worker's own helper.

pub mod control;
pub mod steps;

pub use control::{Act, Asked, Caller, ControlTold, Controls, called_by_a_chat};
pub use steps::{Gesture, Pressed, Step, run_steps};

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
