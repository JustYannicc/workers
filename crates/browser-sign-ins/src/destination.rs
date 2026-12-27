use std::fmt;
use std::future::Future;

use crate::Cookie;

/// What became of one site's cookies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrived {
    pub site: String,
    /// How many the browser there kept, not how many were sent.
    pub arrived: usize,
    /// How many it refused.
    pub refused: usize,
}

/// Why nothing, or not everything, arrived. Carries no text from the other
/// side, which could quote what was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PutError {
    Unreachable,
    /// The other side doesn't take sign-ins, or not from this person.
    NotAllowed,
    NoSuchProfile,
    /// It broke off on the way: some may have arrived.
    BrokenOff,
}

impl fmt::Display for PutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unreachable => "iii can't be reached. Nothing was copied.",
            Self::NotAllowed => "iii doesn't take these sign-ins. Nothing was copied.",
            Self::NoSuchProfile => "That profile isn't there any more. Nothing was copied.",
            Self::BrokenOff => {
                "The connection broke off. Some cookies may have arrived; copying again replaces them."
            }
        })
    }
}

impl std::error::Error for PutError {}

/// Where the picked cookies go: a profile of iii's browser.
///
/// An implementation keeps to this:
///
/// - The cookies of a site replace what the profile has for that site. Sites
///   that aren't among them stay as they are.
/// - A host-only cookie is set without a domain ([`Cookie::domain`]), and an
///   unspecified `SameSite` stays unspecified.
/// - No name and no value goes into a log, a trace, an event, an error or a
///   file on the way.
pub trait Destination {
    fn put(
        &self,
        profile: &str,
        cookies: Vec<Cookie>,
    ) -> impl Future<Output = Result<Vec<Arrived>, PutError>>;
}
