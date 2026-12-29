//! `github::info`: what this worker holds to, for a caller that must know
//! before it lets an agent call the others.

use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::on_notification::NotificationsHealth;

pub const INFO_ID: &str = "github::info";
pub const INFO_DESC: &str = "Say which version of the github worker runs, whether it checks the repository of a call, and whether github::on-notification hears from GitHub. Runs no gh.";

/// Takes nothing.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct InfoRequest {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct InfoResponse {
    /// The worker's version.
    pub version: String,
    /// True: no text in a call chooses the server. Every function reaches the
    /// host gh itself uses, or one that a person listed in `allowed_hosts` of
    /// the configuration. A worker that has no `github::info` passes any host
    /// on to gh. It does not cover `github::exec` and `github::api`, which
    /// reach any host.
    pub repo_boundary: bool,
    /// Whether `github::on-notification` hears from GitHub, and what helps when it does not.
    pub notifications: NotificationsHealth,
    /// True: the worker was started with `--repository-rules`, so
    /// `github::pr::create` refuses where a person has to be asked, and
    /// `github::pr::create-any` is the one to ask about.
    pub repository_rules: bool,
}

pub(crate) fn register(iii: &IIIClient, repository_rules: bool) {
    iii.register_function(
        INFO_ID,
        RegisterFunction::new(move |_: InfoRequest| {
            Ok::<_, Error>(InfoResponse {
                version: env!("CARGO_PKG_VERSION").to_string(),
                repo_boundary: true,
                notifications: crate::on_notification::health(),
                repository_rules,
            })
        })
        .description(INFO_DESC)
        .metadata(crate::titles::metadata(INFO_ID)),
    );
}
