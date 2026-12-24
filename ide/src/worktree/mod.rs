//! `shell::worktree::*`: git worktrees made by the worker, so that a page, a
//! chat and another worker all get the same one.
//!
//! A worktree is a `<repo>.<branch>` folder beside the repository's main
//! checkout, as the IDE page has always made them.

mod base;
mod clone_dir;
mod create;
mod fast_checkout;
mod git;
mod index_stat;

pub use create::{CREATE_FN_ID, CreateRequest, CreateResponse, create};
pub use fast_checkout::{CheckoutCache, Filled};
