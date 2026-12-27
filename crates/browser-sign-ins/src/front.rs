//! What the person sees and answers, in order: browser, profile, sites (none
//! picked), what is about to happen, yes or no, and what became of it.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io;
use std::path::Path;

use crate::sources::{self, Profile, Source};
use crate::{
    Cookie, Destination, Host, KeyError, KeyRequest, KeyStore, ReadError, Secret, Site, SiteCookies,
};

mod terminal;
mod words;

pub use terminal::{RealTerminal, Terminal};

/// Where the cookies go, in the words the person knows it by.
#[derive(Debug, Clone)]
pub struct Target {
    /// The computer iii runs on.
    pub machine: String,
    /// The profile of iii's browser.
    pub profile: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// The cookies were handed over; the person was told how many arrived.
    Copied,
    /// The person stopped, or there was nothing to copy.
    Stopped,
    /// Something went wrong; the person was told what.
    Failed,
    /// There is no way to send: the sites were shown, no cookie was read.
    NoDestination,
}

/// How many sites are shown at once; typing narrows them down.
const SHOWN: usize = 40;

/// Leads the person through one copy. Without a `destination` it ends after the
/// sites, before any cookie is read.
///
/// An error is one of the terminal itself.
pub async fn run<D: Destination>(
    terminal: &mut dyn Terminal,
    host: &Host,
    keys: &dyn KeyStore,
    destination: Option<(&Target, &D)>,
) -> io::Result<Ended> {
    terminal.say(words::WELCOME)?;
    let sources = sources::sources(host);
    let Some(source) = choose_browser(terminal, &sources)? else {
        return stopped(terminal);
    };
    let Some(profile) = choose_profile(terminal, source)? else {
        return stopped(terminal);
    };
    let (id, name) = (source.browser.id, source.browser.name);

    let sites = match once_closed(terminal, name, |_| {
        crate::sites(host, id, &profile.directory)
    })? {
        Attempt::Done(sites) => sites,
        Attempt::Stopped => return stopped(terminal),
        Attempt::Failed(error) => return failed(terminal, &error),
    };
    if sites.is_empty() {
        terminal.say("This profile has no cookies.")?;
        return Ok(Ended::Stopped);
    }
    let Some(picked) = pick_sites(terminal, &sites)? else {
        return stopped(terminal);
    };
    let Some((target, destination)) = destination else {
        terminal.say(words::NO_DESTINATION)?;
        return Ok(Ended::NoDestination);
    };

    terminal.say(&words::about_to_happen(&picked, target))?;
    let answer = terminal.ask("Type copy to go on, anything else stops: ")?;
    if answer.is_none_or(|answer| !answer.trim().eq_ignore_ascii_case("copy")) {
        return stopped(terminal);
    }

    let read = match once_closed(terminal, name, |terminal| {
        let keys = Explained {
            keys,
            terminal: RefCell::new(terminal),
        };
        crate::read(host, &keys, id, &profile.directory, &picked)
    })? {
        Attempt::Done(read) => read,
        Attempt::Stopped => return stopped(terminal),
        Attempt::Failed(error) => return failed(terminal, &error),
    };
    send(terminal, target, destination, read).await
}

async fn send<D: Destination>(
    terminal: &mut dyn Terminal,
    target: &Target,
    destination: &D,
    mut read: Vec<SiteCookies>,
) -> io::Result<Ended> {
    let cookies: Vec<Cookie> = read
        .iter_mut()
        .flat_map(|site| std::mem::take(&mut site.cookies))
        .collect();
    let arrived = if cookies.is_empty() {
        Vec::new()
    } else {
        match destination.put(&target.profile, cookies).await {
            Ok(arrived) => arrived,
            Err(error) => {
                terminal.say(&error.to_string())?;
                return Ok(Ended::Failed);
            }
        }
    };
    terminal.say("")?;
    let mut any = false;
    // Only the picked sites are named, whatever the other side answers.
    for site in &read {
        let there = arrived.iter().find(|there| there.site == site.site);
        any |= there.is_some_and(|there| there.arrived > 0);
        terminal.say(&words::outcome(site, there))?;
    }
    Ok(if any { Ended::Copied } else { Ended::Stopped })
}

fn stopped(terminal: &mut dyn Terminal) -> io::Result<Ended> {
    terminal.say("Stopped. Nothing was copied.")?;
    Ok(Ended::Stopped)
}

fn failed(terminal: &mut dyn Terminal, error: &ReadError) -> io::Result<Ended> {
    terminal.say(&format!("{error} Nothing was copied."))?;
    Ok(Ended::Failed)
}

enum Attempt<T> {
    Done(T),
    Stopped,
    Failed(ReadError),
}

/// Tries again as often as the person wants while the browser is running.
fn once_closed<T>(
    terminal: &mut dyn Terminal,
    browser: &str,
    mut attempt: impl FnMut(&mut dyn Terminal) -> Result<T, ReadError>,
) -> io::Result<Attempt<T>> {
    loop {
        match attempt(terminal) {
            Ok(done) => return Ok(Attempt::Done(done)),
            Err(ReadError::InUse) => {}
            Err(error) => return Ok(Attempt::Failed(error)),
        }
        terminal.say(&format!(
            "Quit {browser} first: it is running and holds its cookies."
        ))?;
        if answer(terminal, "Press Enter to try again, q stops: ")?.is_none() {
            return Ok(Attempt::Stopped);
        }
    }
}

/// What the person typed. `None` when they stop, by `q` or by closing.
fn answer(terminal: &mut dyn Terminal, question: &str) -> io::Result<Option<String>> {
    Ok(terminal
        .ask(question)?
        .map(|answer| answer.trim().to_string())
        .filter(|answer| !answer.eq_ignore_ascii_case("q")))
}

/// Asks for one of `count` numbered lines until there is an answer.
fn choose(terminal: &mut dyn Terminal, question: &str, count: usize) -> io::Result<Option<usize>> {
    loop {
        let Some(answer) = answer(terminal, question)? else {
            return Ok(None);
        };
        match answer.parse::<usize>() {
            Ok(number) if (1..=count).contains(&number) => return Ok(Some(number - 1)),
            _ => terminal.say(&format!("Type a number from 1 to {count}."))?,
        }
    }
}

fn choose_browser<'a>(
    terminal: &mut dyn Terminal,
    sources: &'a [Source],
) -> io::Result<Option<&'a Source>> {
    let (blocked, readable): (Vec<&Source>, Vec<&Source>) =
        sources.iter().partition(|source| source.blocked.is_some());
    if sources.is_empty() {
        terminal.say("There is no browser with cookies on this computer.")?;
    }
    for (index, source) in readable.iter().enumerate() {
        terminal.say(&format!("  {}. {}", index + 1, source.browser.name))?;
    }
    for source in blocked {
        if let Some(why) = source.blocked {
            terminal.say(&format!(
                "  -  {} can't be read. {why}",
                source.browser.name
            ))?;
        }
    }
    if readable.is_empty() {
        return Ok(None);
    }
    let chosen = choose(terminal, "Which browser? (q stops) ", readable.len())?;
    Ok(chosen.map(|index| readable[index]))
}

fn choose_profile<'a>(
    terminal: &mut dyn Terminal,
    source: &'a Source,
) -> io::Result<Option<&'a Profile>> {
    for (index, profile) in source.profiles.iter().enumerate() {
        terminal.say(&format!(
            "  {}. {} ({})",
            index + 1,
            words::shown(&profile.name),
            words::shown(&folder_name(&profile.directory))
        ))?;
    }
    let count = source.profiles.len();
    let chosen = choose(terminal, "Which profile? (q stops) ", count)?;
    Ok(chosen.map(|index| &source.profiles[index]))
}

/// Tells two profiles of the same name apart.
fn folder_name(directory: &Path) -> String {
    directory
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// None is picked at the start. A site keeps its number while the list is
/// narrowed down.
fn pick_sites(terminal: &mut dyn Terminal, sites: &[Site]) -> io::Result<Option<BTreeSet<String>>> {
    let mut picked: BTreeSet<usize> = BTreeSet::new();
    let mut search = String::new();
    loop {
        let matching: Vec<usize> = (0..sites.len())
            .filter(|&index| sites[index].name.contains(&search))
            .collect();
        terminal.say("")?;
        for &index in matching.iter().take(SHOWN) {
            let line = words::site(&sites[index], index + 1, picked.contains(&index));
            terminal.say(&line)?;
        }
        if matching.is_empty() {
            terminal.say("  No site with that in its name.")?;
        } else if matching.len() > SHOWN {
            terminal.say(&format!(
                "  and {} more. Type a part of a name to find one.",
                matching.len() - SHOWN
            ))?;
        }
        terminal.say(&format!(
            "{} of {} sites picked.",
            picked.len(),
            sites.len()
        ))?;

        let Some(answer) = answer(terminal, words::PICK)? else {
            return Ok(None);
        };
        let numbers: Result<Vec<usize>, _> = answer
            .split([' ', ','])
            .filter(|part| !part.is_empty())
            .map(str::parse::<usize>)
            .collect();
        match numbers {
            Ok(numbers) if numbers.is_empty() => {
                if !picked.is_empty() {
                    let names = picked.iter().map(|&index| sites[index].name.clone());
                    return Ok(Some(names.collect()));
                }
                search.clear();
                terminal.say("No site is picked yet.")?;
            }
            Ok(numbers) => {
                for number in numbers {
                    if !(1..=sites.len()).contains(&number) {
                        terminal.say(&format!("There is no site {number}."))?;
                    } else if !picked.remove(&(number - 1)) {
                        picked.insert(number - 1);
                    }
                }
            }
            Err(_) => search = answer.to_ascii_lowercase(),
        }
    }
}

/// Says why the system is about to ask, right before it does. Without the
/// words there is no question.
struct Explained<'k, 't> {
    keys: &'k dyn KeyStore,
    terminal: RefCell<&'t mut dyn Terminal>,
}

impl KeyStore for Explained<'_, '_> {
    fn passphrase(&self, request: &KeyRequest) -> Result<Secret, KeyError> {
        self.terminal
            .borrow_mut()
            .say(&words::before_the_key(request))
            .map_err(|_| KeyError::Refused)?;
        self.keys.passphrase(request)
    }
}
