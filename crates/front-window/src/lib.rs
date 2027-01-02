//! Two questions to a Mac: which window is [`in_front`], and what does one
//! [`look`] like, by its number, also while another window covers it.
//!
//! Neither answers for a password manager, for an app on the caller's own list,
//! or for a window whose app forbids pictures of it: then there is an error, and
//! never the window behind it.
//!
//! It is a library and nothing else: it listens to no key, keeps nothing and
//! registers no function. macOS's permission (Screen Recording) is the caller's
//! to ask for; without it windows have no titles, and a picture fails or shows
//! none of them.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

#[cfg(target_os = "macos")]
mod list;
#[cfg(target_os = "macos")]
mod mac;
mod window;

use std::fmt;

/// A window, as it was when it was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Front {
    /// Its number for [`look`], the same for as long as the window is there.
    pub id: u32,
    pub pid: u32,
    /// The app's name, in the person's language.
    pub app: String,
    /// Empty when it has none.
    pub title: String,
    pub bounds: Bounds,
}

/// A place on the screen, in points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// A PNG, or a JPEG where that would be too large.
#[derive(Debug, Clone)]
pub struct Picture {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
}

/// A picture, and what its window was at the same moment.
#[derive(Debug, Clone)]
pub struct Look {
    pub window: Front,
    pub picture: Picture,
}

/// Why there is no window, or no picture of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum No {
    /// None is there, or its app lets nobody take pictures of it.
    Window,
    /// It is a password manager's, or of an app on the caller's list.
    Excluded(String),
    /// macOS or the encoder failed: for the log.
    Failed(String),
}

impl fmt::Display for No {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Window => f.write_str("there is no window that can be captured"),
            Self::Excluded(app) => write!(f, "{app} is never captured"),
            Self::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for No {}

/// The window the person looks at: of the app in front, a dialog it waits for,
/// else the first that is no panel. `never`: more apps that are left out, by name.
#[cfg(target_os = "macos")]
pub fn in_front(never: &[String]) -> Result<Front, No> {
    mac::in_front(never)
}

/// A picture of the window with this number, also when others cover it, with its
/// app and title from the same moment. Whether its app is left out is looked up
/// again.
#[cfg(target_os = "macos")]
pub fn look(id: u32, never: &[String]) -> Result<Look, No> {
    mac::look(id, never)
}
