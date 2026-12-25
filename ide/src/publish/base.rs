//! Which remote a branch's pull request goes to.

use super::address::Address;
use super::checkout::Checkout;
use super::settings::{Remote, Settings, base_place};

/// The remote a pull request goes to. In this order: where it was noted to go
/// when the branch was pushed, what `gh repo set-default` chose, the remote the
/// branch follows if it isn't pushed there, and an original called `upstream`.
/// Else where it is pushed.
pub(super) async fn base_of(
    checkout: &Checkout,
    settings: &Settings,
    push: &Remote,
    from: Option<&str>,
) -> Result<Remote, String> {
    let Some(here) = push.first() else {
        return Ok(push.clone());
    };
    // A pull request stays on its host.
    let is_beside = |other: &Remote| other.first().is_some_and(|there| there.is_beside(here));
    if let Some(noted) = from.and_then(|branch| settings.get(&base_place(branch)))
        && let Some(base) = checkout
            .find(settings, push, |address| address.is_at(noted))
            .await?
            .filter(is_beside)
    {
        return Ok(base);
    }
    let resolved = match settings.resolved() {
        Some((remote, "base")) if remote == push.name => Some(push.clone()),
        Some((remote, "base")) if settings.remotes().contains(remote) => {
            Some(checkout.source(remote).await?)
        }
        Some((_, scope)) => {
            let is_it = |address: &Address| {
                let own = address.scope.as_deref();
                own.is_some_and(|own| own.eq_ignore_ascii_case(scope))
            };
            checkout.find(settings, push, is_it).await?
        }
        None => None,
    };
    if let Some(resolved) = resolved.filter(is_beside) {
        return Ok(resolved);
    }
    let follows = from.and_then(|branch| settings.upstream(branch));
    if let Some((remote, _)) = follows.filter(|(remote, _)| *remote != push.name) {
        let followed = checkout.source(remote).await?;
        if is_beside(&followed) {
            return Ok(followed);
        }
    }
    if settings.remotes().contains("upstream") {
        let original = checkout.source("upstream").await?;
        let is_another = original
            .first()
            .is_some_and(|there| !there.is_same_place(here));
        if is_beside(&original) && is_another {
            return Ok(original);
        }
    }
    Ok(push.clone())
}
