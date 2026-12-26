//! For a worker whose functions a person decides one call at a time.
//!
//! Such a function runs only on an answer that the approval gate signed, to
//! exactly this call, after a person was shown all of it, once. Nothing else lets
//! it run: no rule, no earlier yes, and no other worker that answers in the gate's
//! place. The form of a call, its digest and the signed text are those of
//! [`person-approval`](https://github.com/JustYannicc/iii-workers/tree/main/packages/person-approval),
//! and the tests hold this crate to answers that it made.
//!
//! [`take_yes`] is the check by itself. [`Asks`] is a whole function: what it
//! does, what a person reads of it, and what is read again after their yes.

mod asks;
mod call;
mod canonical;
mod key;
mod receipt;
mod signs;
#[cfg(feature = "testing")]
pub mod testing;

pub use asks::{
    Approved, Asks, LINE, Mark, NOT_AS_APPROVED, TOO_LONG, UNREADABLE, Wrong, answer, describe,
    describer_of, loose_parts, mark, mark_as, refused, register_describer,
};
pub use call::{Call, CallOf, Whole};
pub use key::KEY_ENV;
pub use receipt::{NEEDS_APPROVAL, Yes, take_yes};
pub use signs::{Line, check_line, quoted};

use iii_sdk::errors::Error;

/// The first words of every refusal.
pub const NOTHING: &str = "Nothing was changed.";

/// An error that a caller can tell by its code.
fn failure(code: &str, message: String) -> Error {
    Error::Remote {
        code: code.to_string(),
        message,
        stacktrace: None,
    }
}
