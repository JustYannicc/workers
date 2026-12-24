//! Systems that are not asked.

use std::path::Path;

use crate::{Connection, Started, Why};

pub(crate) fn holders(_: &Connection, _: Option<u32>) -> Result<Vec<u32>, Why> {
    Err(Why("this system is not asked who has a connection".into()))
}

pub(crate) fn started(_: u32) -> Option<Started> {
    None
}

pub(crate) fn said(_: &Started) -> Option<String> {
    None
}

pub(crate) fn parents() -> Vec<(u32, u32)> {
    Vec::new()
}

pub(crate) fn runs(_: u32, _: &Path) -> bool {
    false
}
