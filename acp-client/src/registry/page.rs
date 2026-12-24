//! What a person sees before they install an agent. Their yes is to exactly
//! this: its fingerprint covers every field.

use std::collections::BTreeMap;
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::fetch::Seen;
use super::record::{can_be_key, free_folder};
use super::unpack::Form;
use super::{Agent, Download, Platform};

const FIRST_START: &str = "iii starts it once afterwards, to learn its models. From then on it can do on this computer whatever you can, whatever folder it is in.";
const SIGNATURE: &str = "Who signed its program file, if anybody did, shows after the download.";

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Page {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub authors: Vec<String>,
    pub license: Option<String>,
    pub website: Option<String>,
    pub repository: Option<String>,
    /// The iii harness that runs this agent: use that one.
    pub harness: Option<String>,
    /// The computer the agent would be installed on.
    pub computer: Option<String>,
    /// What would be downloaded and started. None when nothing can be.
    pub program: Option<Program>,
    /// Why it can't be installed, for the person. None: it can.
    pub refusal: Option<String>,
    /// What else to know before a yes, one sentence each.
    pub notes: Vec<String>,
    /// Of everything above.
    pub fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Program {
    pub address: String,
    /// Where its redirects end, without the query, which can carry a
    /// signature that is another one each time.
    pub ends_at: Option<String>,
    pub size: Option<u64>,
    /// The checksum the list names.
    pub sha256: Option<String>,
    /// The folder it would go to.
    pub folder: String,
    /// The file in that folder that is started, and its arguments.
    pub command: Vec<String>,
    pub env: BTreeMap<String, String>,
}

/// The page of `agent` for a computer of the platform `here`. `seen` is what
/// the publisher's server said about the download, when it was asked.
pub(super) fn page(
    agent: &Agent,
    here: Option<Platform>,
    seen: Option<&Result<Seen, String>>,
    folder: &Path,
    computer: Option<String>,
) -> Page {
    let download = agent.download_here(here);
    let refusal = agent.refusal(here).or_else(|| match seen {
        Some(Err(error)) => Some(format!("The download can't be reached. {error}")),
        _ => None,
    });
    let seen = seen.and_then(|seen| seen.as_ref().ok());
    let mut notes = Vec::new();
    if refusal.is_none() {
        notes.push(FIRST_START.to_string());
        if here.is_some_and(Platform::is_mac) {
            notes.push(SIGNATURE.to_string());
        }
    }
    let mut page = Page {
        id: agent.id.clone(),
        name: agent.name.clone(),
        version: agent.version.clone(),
        description: agent.description.clone(),
        authors: agent.authors.clone(),
        license: agent.license.clone(),
        website: agent.website.clone(),
        repository: agent.repository.clone(),
        harness: agent.harness.map(str::to_string),
        computer,
        program: download.map(|download| program(agent, download, seen, folder)),
        refusal,
        notes,
        fingerprint: String::new(),
    };
    page.fingerprint = fingerprint(&page);
    page
}

fn program(agent: &Agent, download: &Download, seen: Option<&Seen>, folder: &Path) -> Program {
    let sum = download.sha256.as_deref().unwrap_or("unchecked");
    let version = format!("{}-{}", agent.version, sum.get(..12).unwrap_or(sum));
    let mut command = vec![download.command.clone()];
    command.extend(download.launch.args.iter().cloned());
    Program {
        address: download.address.clone(),
        ends_at: seen.map(|seen| without_query(&seen.address)),
        size: seen.and_then(|seen| seen.size),
        sha256: download.sha256.clone(),
        folder: free_folder(folder, &agent.id, &version)
            .display()
            .to_string(),
        command,
        env: download.launch.env.clone(),
    }
}

pub(super) fn without_query(address: &str) -> String {
    let end = address.find(['?', '#']).unwrap_or(address.len());
    address[..end].to_string()
}

fn fingerprint(page: &Page) -> String {
    let text = serde_json::to_string(page).expect("a page serializes");
    format!("{:x}", Sha256::digest(text))
}

impl Agent {
    pub(super) fn download_here(&self, here: Option<Platform>) -> Option<&Download> {
        self.download(here?)
    }

    /// Why this agent can't be installed on a computer of the platform
    /// `here`, whatever its publisher's server says.
    pub fn refusal(&self, here: Option<Platform>) -> Option<String> {
        if self.harness.is_some() {
            return Some("iii runs this agent in a harness of its own. Use that one.".into());
        }
        if !can_be_key(&self.id) {
            return Some("Its id is too long, or has characters iii can't use in a name.".into());
        }
        match self.download_here(here) {
            Some(download) if download.sha256.is_none() => Some(
                "Its publisher names no checksum, so nobody can check whether the file arrives as published.".into(),
            ),
            Some(download) if Form::of(&download.address).is_none() => {
                Some("It is packed in a way iii can't unpack.".into())
            }
            Some(_) => None,
            None if self.npm.is_some() => {
                Some("It comes from npm, which iii can't install from yet.".into())
            }
            None if self.python.is_some() => {
                Some("It comes from Python's package index, which iii can't install from yet.".into())
            }
            None => Some("Its publisher has no version for this computer.".into()),
        }
    }
}
