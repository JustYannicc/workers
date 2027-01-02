use std::ffi::c_void;

use xcap::Window;

use super::list::{Listed, window, windows_of};
use super::window::{Seen, app_of, encode, front, is_excluded};
use super::{Front, Look, No};

/// A window whose title changes while its picture is taken is taken again.
const TRIES: u32 = 3;

unsafe extern "C" {
    /// Of libproc, a part of libSystem.
    fn proc_pidpath(pid: i32, buffer: *mut c_void, size: u32) -> i32;
}

fn all() -> Result<Vec<Window>, No> {
    Window::all().map_err(|e| No::Failed(format!("the windows can't be listed: {e}")))
}

pub fn in_front(never: &[String]) -> Result<Front, No> {
    let pid = all()?
        .iter()
        .find(|w| w.is_focused().unwrap_or(false))
        .and_then(|w| w.pid().ok())
        .ok_or(No::Window)?;
    let mut windows = windows_of(pid);
    let seen: Vec<Seen> = windows.iter().map(|w| w.seen.clone()).collect();
    let at = front(&seen).ok_or(No::Window)?;
    may_be_seen(windows.swap_remove(at), never)
}

pub fn look(id: u32, never: &[String]) -> Result<Look, No> {
    let now = || may_be_seen(window(id).ok_or(No::Window)?, never);
    let mut before = now()?;
    for _ in 0..TRIES {
        let found = all()?
            .into_iter()
            .find(|w| w.id().is_ok_and(|its| its == id))
            .ok_or(No::Window)?;
        let image = found
            .capture_image()
            .map_err(|e| No::Failed(format!("the window can't be captured: {e}")))?;
        // Another page or file may have come into it meanwhile.
        let after = now()?;
        if (&after.app, &after.title) == (&before.app, &before.title) {
            let picture = encode(image).map_err(No::Failed)?;
            return Ok(Look {
                window: after,
                picture,
            });
        }
        before = after;
    }
    Err(No::Failed("the window changes all the time".into()))
}

fn may_be_seen(window: Listed, never: &[String]) -> Result<Front, No> {
    if !window.seen.allowed {
        return Err(No::Window);
    }
    // An app that hides what it is may be one of those never captured.
    let program = program_of(window.pid).ok_or(No::Window)?;
    if is_excluded(&[&window.app, app_of(&program)], never) {
        return Err(No::Excluded(window.app));
    }
    Ok(Front {
        id: window.id,
        pid: window.pid,
        app: window.app,
        title: window.seen.title,
        bounds: window.bounds,
    })
}

/// The path of the program that runs as `pid`.
fn program_of(pid: u32) -> Option<String> {
    // PROC_PIDPATHINFO_MAXSIZE
    let mut path = vec![0u8; 4096];
    // SAFETY: it writes at most `size` bytes, and answers how many.
    let length = unsafe {
        proc_pidpath(
            i32::try_from(pid).ok()?,
            path.as_mut_ptr().cast(),
            path.len() as u32,
        )
    };
    let length = usize::try_from(length).ok().filter(|&n| n > 0)?;
    path.truncate(length);
    String::from_utf8(path).ok()
}
