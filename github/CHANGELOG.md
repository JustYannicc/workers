# Changelog

## Unreleased

### Changed

- **`github::pr::merge` needs `head_sha`,** the commit you have read. Until now a
  call without it merged whatever had been pushed last. Now it is refused with
  `head_needed`, and the message names the newest commit: look at it, then call
  again with it. With a newer commit than the one you name nothing is merged
  (`head_moved`), as before.
- **`github::pr::merge` waits for GitHub.** While GitHub is still working out
  whether a pull request can go in, the worker looks again after two seconds, and
  then refuses with `merge_unknown`. Try again in a moment. `auto: true` is not
  affected.
