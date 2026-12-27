use std::collections::BTreeSet;

use super::Target;
use crate::host::Os;
use crate::{Arrived, KeyRequest, LeftOut, Site, SiteCookies};

pub(super) const WELCOME: &str = "\
This copies sign-ins from a browser on this computer to iii's browser, for the
sites you pick. Nothing is copied before you say so. The browser here stays
signed in.
";

pub(super) const PICK: &str = "Numbers pick or unpick, letters search, Enter goes on, q stops: ";

pub(super) const NO_DESTINATION: &str = "\
This version can't send sign-ins to iii yet, so it ends here. No cookie was
read, and nothing was copied.";

/// Text from a file, without what could move the cursor, hide something or
/// turn the writing direction, and not longer than a line.
pub(super) fn shown(text: &str) -> String {
    text.chars()
        .take(80)
        .map(|c| match c {
            '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}' => '?',
            c if c.is_control() => '?',
            c => c,
        })
        .collect()
}

fn cookies(count: usize) -> String {
    if count == 1 {
        "1 cookie".to_string()
    } else {
        format!("{count} cookies")
    }
}

pub(super) fn site(site: &Site, number: usize, picked: bool) -> String {
    let mark = if picked { 'x' } else { ' ' };
    let name = shown(&site.name);
    let count = cookies(site.cookies);
    if site.left_out == 0 {
        format!("  [{mark}] {number}. {name}: {count}")
    } else {
        format!(
            "  [{mark}] {number}. {name}: {count}, and {} that can't be copied",
            site.left_out
        )
    }
}

pub(super) fn about_to_happen(picked: &BTreeSet<String>, target: &Target) -> String {
    let sites: Vec<String> = picked.iter().map(|site| shown(site)).collect();
    let which = if sites.len() == 1 {
        "this site".to_string()
    } else {
        format!("these {} sites", sites.len())
    };
    format!(
        "\nYour sign-ins for {which} are copied to {}, into the profile {}:\n  {}\n\
         Agents that may use this profile are signed in there too. What the profile\n\
         already has for {which} is replaced.\n",
        shown(&target.machine),
        shown(&target.profile),
        sites.join("\n  "),
    )
}

pub(super) fn before_the_key(request: &KeyRequest) -> String {
    let browser = request.browser;
    let how = match request.os {
        Os::MacOs => {
            let item = request.keychain.map_or("its key", |(service, _)| service);
            format!(
                "macOS now asks whether this program may use \"{item}\" from your keychain, and\n\
                 for your password. Choose Allow, not Always Allow: it is needed once."
            )
        }
        Os::Linux | Os::Windows => {
            "Your keyring may now ask for its password, to hand that key out.".to_string()
        }
    };
    format!(
        "\n{browser} locks its cookies with a key, so they can't be read without it. {how}\n\
         The key isn't kept or sent. If you say no, nothing is copied.\n"
    )
}

fn why(reason: LeftOut) -> &'static str {
    match reason {
        LeftOut::Partitioned => "valid only inside another site, which can't be carried over",
        LeftOut::Container => "of a container or a private window",
        LeftOut::Locked => "locked with a key that can't be had",
        LeftOut::Expired => "expired",
        LeftOut::Damaged => "not readable",
    }
}

/// What became of one site: how many arrived, and what was left out and why.
pub(super) fn outcome(site: &SiteCookies, there: Option<&Arrived>) -> String {
    let mut line = format!(
        "{}: {} arrived",
        shown(&site.site),
        cookies(there.map_or(0, |there| there.arrived))
    );
    let mut left_out: Vec<String> = site
        .left_out
        .iter()
        .map(|(&reason, count)| format!("{count} {}", why(reason)))
        .collect();
    if let Some(there) = there.filter(|there| there.refused > 0) {
        left_out.push(format!("{} refused by iii's browser", there.refused));
    }
    if !left_out.is_empty() {
        line.push_str("\n  Left out: ");
        line.push_str(&left_out.join(", "));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_from_a_file_cannot_steer_the_terminal() {
        assert_eq!(shown("Work\u{1b}[2J\r\n"), "Work?[2J??");
        assert_eq!(shown("a\u{202e}b\u{200b}"), "a?b?");
        assert_eq!(shown(&"x".repeat(500)).len(), 80);
        assert_eq!(shown("Zoë, 仕事"), "Zoë, 仕事");
    }

    #[test]
    fn what_is_about_to_happen_names_everything() {
        let target = Target {
            machine: "made-up-server".to_string(),
            profile: "Work".to_string(),
        };
        let picked = BTreeSet::from(["a.example".to_string(), "b.example".to_string()]);
        let text = about_to_happen(&picked, &target);
        for part in [
            "these 2 sites are copied to made-up-server, into the profile Work",
            "a.example",
            "b.example",
            "Agents that may use this profile are signed in there too",
        ] {
            assert!(text.contains(part), "{part:?} is missing in {text:?}");
        }
    }

    #[test]
    fn the_keychain_question_is_explained() {
        let text = before_the_key(&KeyRequest {
            os: Os::MacOs,
            browser: "Chrome",
            keychain: Some(("Chrome Safe Storage", "Chrome")),
            application: None,
        });
        assert!(text.contains("Chrome Safe Storage"), "{text}");
        assert!(text.contains("nothing is copied"), "{text}");
    }
}
