# Provenance of the vendored terminal engine

The shared terminal runs the Ghostty VT engine, as T3 Code does. These bytes are
pinned so that anyone can rebuild the same ones and compare.

## libghostty-vt (the WASM)

- Upstream: the Ghostty project, C ABI crate `libghostty-vt`.
- Pinned revision: `573c4a21e02311ae87844af26b6a7a179f82858e`.
- Toolchain: Zig 0.17.0.
- Built by T3's `apps/web/scripts/build-libghostty-wasm.sh` from `native/libghostty-vt`
  (the pin and the build recipe live there, upstream).
- Vendored files and their SHA-256:
  - `vendor/ghostty-vt.wasm` — `db55deece96c55d7f97ec52bdb929fda843ff15ff1ad42b29b662b67b67e611b`
  - `vendor/ghostty-write-pty.wasm` — `5e94c2a7dc393cab0b43be85db31a81bf2d4a3aeebb656cadf779db8447f565d`

To rebuild: check out the pinned revision, install Zig 0.17.0, run the build
script, and the two `.wasm` files must hash to the values above. If T3 or the
Ghostty project publishes a built artifact, compare against these.

## The adapter

Ported from T3's `@t3tools/terminal-ghostty` (`packages/terminal-ghostty/src`):
`core.ts`, `surface.ts`, `renderer.ts`, `runtime.ts`, `links.ts`, `keyCodes.ts`,
`host.ts`. iii adaptations: the `?url` WASM imports become iii module assets
(loaded by `host.importModule` only when a terminal is first shown, never in
`page.js`), and T3's `@t3tools/shared` helpers (keybindings, keyboard layout,
link detection) are vendored or mapped to iii's own. `surface.ts` takes the asset
loader as an option and no longer reads the clipboard on the paste shortcut;
`links.ts` uses `.sort` for ES2023's `.toSorted`. `surface.ts` also gains an
optional `onScroll` option, fired from its own `scrollViewport`/`scrollToBottom`,
so a host shows a "jump to bottom" affordance without polling — not in T3's
adapter.

## The font

`vendor/SymbolsNerdFontMono-Regular.woff2` — Symbols Nerd Font, MIT, see
`vendor/SymbolsNerdFont-LICENSE`.
