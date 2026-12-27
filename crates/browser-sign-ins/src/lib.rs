//! Copies the sign-ins a person picks from a browser on their own computer.
//!
//! A sign-in is a site's cookies. The person starts the program, picks a
//! browser, a profile and the sites, reads what is about to happen and says
//! yes, each time ([`front`]). The parts below it:
//!
//! - [`sources`]: which browsers and profiles are here, those that can't be
//!   read included, with the reason;
//! - [`sites`]: a profile's sites with how many cookies each has, and nothing
//!   else about them;
//! - [`read`]: the cookies of the picked sites, and what was left out and why;
//! - [`Destination`]: where they go.
//!
//! What holds everywhere:
//!
//! - No error, `Debug` or message names a cookie, a value or a key.
//! - A profile's path has to be one [`sources`] lists at that moment.
//! - A browser's own files are only read. Its database is copied to a private
//!   folder first, which is gone before the call returns.
//! - A cookie that can't be taken over as it is stays behind. None is changed
//!   so that it fits.
//! - Where to look is a parameter ([`Host`]), so tests never look at a real
//!   profile, and the keychain is one too ([`KeyStore`]).
//!
//! The finding and reading of browsers is ported from T3 Code, see `NOTICE`.

mod chromium;
mod cookie;
mod database;
mod destination;
mod firefox;
pub mod front;
mod host;
mod keys;
mod profiles;
mod read;
mod running;
mod safari;
mod secret;
mod sources;

pub use cookie::{Cookie, LeftOut, SameSite, Site, SiteCookies, site_of};
pub use database::remove_leftovers;
pub use destination::{Arrived, Destination, PutError};
pub use host::{Host, Os};
pub use keys::{KeyError, KeyRequest, KeyStore, SystemKeys};
pub use read::{ReadError, read, sites};
pub use secret::Secret;
pub use sources::{BROWSERS, Blocked, Browser, Engine, Profile, Source, sources};

/// The third-party notices. The program is one file, so it carries them.
pub const NOTICES: &str = include_str!("../NOTICE");
