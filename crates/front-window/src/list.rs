//! Windows from macOS's own list. xcap leaves out windows
//! whose app forbids pictures of them, and says nothing of it: the one behind
//! would be captured instead.

use std::ffi::c_void;

use objc2_core_foundation::{CFDictionary, CFNumber, CFNumberType, CFString, CGRect};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
};

use super::Bounds;
use super::window::Seen;

pub struct Listed {
    pub id: u32,
    pub pid: u32,
    pub app: String,
    pub bounds: Bounds,
    pub seen: Seen,
}

/// `kCGNormalWindowLevel`, `kCGFloatingWindowLevel` and `kCGModalPanelWindowLevel`.
const NORMAL: i32 = 0;
const FLOATING: i32 = 3;
const MODAL: i32 = 8;

/// The app's windows on screen, top first, with the dialogs it waits for. Those
/// that float above others only when it has nothing else: they are palettes
/// then, not the window meant.
pub fn windows_of(pid: u32) -> Vec<Listed> {
    let its = on_screen().into_iter().filter(|(_, w)| w.pid == pid);
    let (floating, windows): (Vec<_>, Vec<_>) = its.partition(|(layer, _)| *layer == FLOATING);
    let meant = if windows.is_empty() {
        floating
    } else {
        windows
    };
    meant.into_iter().map(|(_, w)| w).collect()
}

/// The window with this number, whoever's it is.
pub fn window(id: u32) -> Option<Listed> {
    let mut all = on_screen().into_iter().map(|(_, w)| w);
    all.find(|w| w.id == id)
}

/// Every app's, each with its layer. Never menus or menu bar items.
fn on_screen() -> Vec<(i32, Listed)> {
    let Some(all) = CGWindowListCopyWindowInfo(
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements,
        0,
    ) else {
        return Vec::new();
    };
    let mut windows = Vec::new();
    for i in 0..all.count() {
        // SAFETY: the list holds dictionaries, and outlives this loop.
        let Some(window) = (unsafe { all.value_at_index(i).cast::<CFDictionary>().as_ref() })
        else {
            continue;
        };
        let Some(layer @ (NORMAL | FLOATING | MODAL)) = number(window, "kCGWindowLayer") else {
            continue;
        };
        let (Some(id), Some(pid), Some(bounds)) = (
            number(window, "kCGWindowNumber"),
            number(window, "kCGWindowOwnerPID").and_then(|pid| u32::try_from(pid).ok()),
            rect(window),
        ) else {
            continue;
        };
        let listed = Listed {
            id: id as u32,
            pid,
            app: text(window, "kCGWindowOwnerName"),
            seen: Seen {
                title: text(window, "kCGWindowName"),
                width: bounds.width,
                height: bounds.height,
                modal: layer == MODAL,
                // 0 is kCGWindowSharingNone.
                allowed: number(window, "kCGWindowSharingState") != Some(0),
            },
            bounds,
        };
        windows.push((layer, listed));
    }
    windows
}

fn value(window: &CFDictionary, key: &str) -> *const c_void {
    let key = CFString::from_str(key);
    let key: *const CFString = &*key;
    // SAFETY: the key is a CFString for as long as this call.
    unsafe { window.value(key.cast()) }
}

fn number(window: &CFDictionary, key: &str) -> Option<i32> {
    let mut found = 0i32;
    // SAFETY: the keys asked for hold numbers, and `IntType` writes an `i32`.
    let read = unsafe {
        value(window, key)
            .cast::<CFNumber>()
            .as_ref()?
            .value(CFNumberType::IntType, (&raw mut found).cast())
    };
    read.then_some(found)
}

/// Empty when there is none, as for a window without a title.
fn text(window: &CFDictionary, key: &str) -> String {
    // SAFETY: the keys asked for hold strings.
    unsafe { value(window, key).cast::<CFString>().as_ref() }
        .map(ToString::to_string)
        .unwrap_or_default()
}

fn rect(window: &CFDictionary) -> Option<Bounds> {
    let mut found = CGRect::default();
    // SAFETY: this key holds a rectangle as a dictionary.
    let read = unsafe {
        let bounds = value(window, "kCGWindowBounds")
            .cast::<CFDictionary>()
            .as_ref()?;
        CGRectMakeWithDictionaryRepresentation(Some(bounds), &mut found)
    };
    read.then_some(Bounds {
        x: found.origin.x as i32,
        y: found.origin.y as i32,
        width: found.size.width as u32,
        height: found.size.height as u32,
    })
}
