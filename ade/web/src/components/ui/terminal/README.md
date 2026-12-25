# Shared terminal

One terminal for every place iii shows one — the IDE, tmux, the agent terminals
and the sign-in window — on the Ghostty VT engine (libghostty), as decided on
25 December 2026. It replaces the four separate xterm set-ups.

It runs in the console (`ade/web/src/components/ui`) and reaches worker pages as a
shared component through `ade/web/src/lib/console-api.ts`, registered by name in
`packages/console-ui` (`component-names.mjs`, `index.d.ts`). So the engine and its
WASM are loaded once, by the console, never bundled into each worker page.

**Status:** the engine, T3's adapter (`src/`, kept diffable) and the
`SharedTerminal` component are here ([PROVENANCE.md](PROVENANCE.md),
[NOTICE](NOTICE)). No page uses it yet. The xterm fallback and the IDE adoption
follow. The `packages/console-ui` name and type ride the next shared console-ui
push.

## What a program in the terminal cannot do

Stricter than T3, and to be kept when `src/` is synced again:

- **Links** open only on the user's click and only as http or https
  (`openableLink` in `SharedTerminal.tsx`). T3 also opens files.
- **The clipboard** is never read. T3's `surface.ts` calls
  `navigator.clipboard.readText` on the paste shortcut; that block is taken out.
  Paste is the browser's own paste event. OSC 52 neither reads nor writes.

## How the WASM loads

Only when a terminal is first **shown**, through `host.importModule` as a module
asset — never in `page.js`, never when iii or a worker page starts (agreed with
the opening-budget owner). A hidden terminal must not load it. Each worker that
ships the terminal carries a build-time guard: an assert over esbuild's
`metafile` that `page.js`'s inputs contain none of the terminal package's files
(an inlined WASM has no filename, so the check is on the build list, not names).

A browser whose WASM cannot start falls back to today's xterm, with one line
saying so.
