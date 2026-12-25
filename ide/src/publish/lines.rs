//! Which of the files git knows are others than in the last commit, and by how
//! many lines.

use std::collections::BTreeSet;

use super::checkout::Checkout;
use super::git::look;

/// What `git diff` says about the files git knows, against the last commit.
#[derive(Default)]
pub(super) struct Lines {
    pub files: BTreeSet<Vec<u8>>,
    pub added: u64,
    pub removed: u64,
}

impl Lines {
    pub async fn since_last_commit(checkout: &Checkout) -> Result<Self, String> {
        let since = match checkout.commit("HEAD").await? {
            Some(head) => head,
            None => checkout.empty_tree().await?,
        };
        let counts = checkout
            .git
            .read(look(&[
                "diff",
                "--numstat",
                "-z",
                "--no-renames",
                "--no-ext-diff",
                "--no-textconv",
                "--ignore-submodules=dirty",
                &since,
                "--",
            ]))
            .await?;
        let mut lines = Self::default();
        for entry in counts.stdout.split(|byte| *byte == 0) {
            let mut fields = entry.splitn(3, |byte| *byte == b'\t');
            let (Some(added), Some(removed), Some(name)) =
                (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            // A binary file has `-` for both.
            let count = |field: &[u8]| {
                String::from_utf8_lossy(field)
                    .trim()
                    .parse::<u64>()
                    .unwrap_or(0)
            };
            lines.added += count(added);
            lines.removed += count(removed);
            lines.files.insert(name.to_vec());
        }
        Ok(lines)
    }
}
