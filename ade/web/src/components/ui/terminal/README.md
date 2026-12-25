# Shared terminal

One terminal for every place iii shows one — the IDE, tmux, the agent terminals
and the sign-in window — on the Ghostty VT engine (libghostty), as decided on
25 December 2026. It replaces the four separate xterm set-ups.

It runs in the console (`ade/web/src/components/ui`) and reaches worker pages as a
shared component through `ade/web/src/lib/console-api.ts`, registered by name in
`packages/console-ui` (`component-names.mjs`, `index.d.ts`). So the engine and its
WASM are loaded once, by the console, never bundled into each worker page.

**Status:** foundation only. This commit vendors the pinned engine, font and
licences ([PROVENANCE.md](PROVENANCE.md), [NOTICE](NOTICE)). The adapter port,
the `SharedTerminal` interface, the xterm fallback and the IDE adoption follow
as the next commits of this change. The `packages/console-ui` name and type ride
the next shared console-ui push.

## How the WASM loads

Only when a terminal is first **shown**, through `host.importModule` as a module
asset — never in `page.js`, never when iii or a worker page starts (agreed with
the opening-budget owner). A hidden terminal must not load it. Each worker that
ships the terminal carries a build-time guard: an assert over esbuild's
`metafile` that `page.js`'s inputs contain none of the terminal package's files
(an inlined WASM has no filename, so the check is on the build list, not names).

A browser whose WASM cannot start falls back to today's xterm, with one line
saying so.
