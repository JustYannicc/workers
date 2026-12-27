# iii-browser-sign-ins

Copies sign-ins from a browser on a person's own computer to iii's browser,
which often runs on another machine. The person starts it, picks the sites one
by one, and says yes each time.

```bash
copy-sign-ins
```

**It can't send anything yet.** The way to the engine isn't built: the program
shows browsers, profiles and sites, and ends before it reads a cookie. What is
missing is one implementation of `Destination`.

## What it does

1. Lists the browsers here and their profiles. One that can't be read is listed
   with the reason.
2. Shows the profile's sites with how many cookies each has. None is picked.
3. Says which sites go to which machine, into which profile, and that agents
   allowed to use that profile are signed in there too. Only `copy` goes on.
4. Says why the keychain or the keyring is about to ask, if it is needed.
5. Reads the cookies of the picked sites and hands them to the destination.
6. Shows how many arrived per site, and what was left out and why.

It runs only with a terminal on both ends, so a script or an agent can't start
it through a pipe. A program that brings a terminal of its own can still pose as
a person: this keeps accidents out, not an attacker who already runs programs
as that person.

## Which browsers

| Browser | macOS | Linux | Windows |
|---|---|---|---|
| Chrome, Chromium, Edge, Brave, Vivaldi, Opera, Helium | yes | yes | shown, can't be read |
| Arc | yes | - | - |
| Firefox, Zen | yes | yes | yes |
| Safari | with Full Disk Access | - | - |

On Windows, Chromium binds the key of its cookies to the browser itself. The
browser has to be closed while its cookies are read; Safari may stay open.

## What stays behind

Only cookies are copied: no passwords, no local storage. A cookie that iii's
browser can't take over as it is stays behind and is counted, never changed so
that it fits: one valid only inside another site (partitioned), one of a Firefox
container or a private window, one locked with a key that can't be had, an
expired one, and one that isn't readable text.

## What is kept from view

- No message, error or `Debug` names a cookie, a value or a key. Both are
  `Secret`, which prints `[hidden]` and is wiped when dropped. SQLite's own
  buffers and what the system's keyring hands over are not wiped.
- A database is copied to a folder only the person can open, read there, and
  removed before the program asks anything. Ctrl-C has no effect in between; a
  copy that `kill -9` leaves behind goes at the first start ten minutes later.
- The names and values of sites that weren't picked are not read. The copy holds
  them while it exists, as the browser's own file does.

## The parts

| Part | What it is |
|---|---|
| `sources(host)` | the browsers and their profiles |
| `sites(host, browser, profile)` | the sites of a profile, counts only |
| `read(host, keys, browser, profile, picked)` | the cookies of the picked sites |
| `Destination` | where they go; its documentation says what it has to keep to |
| `front::run` | the conversation with the person |

`Host` names the folders to look in and `KeyStore` answers for the keychain.
Tests pass a temporary folder and a made-up key; none may look at a real
profile, keychain or keyring.

The finding and reading of browsers is ported from T3 Code (MIT), see
[`NOTICE`](NOTICE). `copy-sign-ins --notices` prints it.
