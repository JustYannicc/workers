# DuckDuckGo Autofill (vendored part)

The field and form classifier of [duckduckgo-autofill](https://github.com/duckduckgo/duckduckgo-autofill),
copyright (c) 2021 Duck Duck Go, Inc., under the Apache License 2.0 (`LICENSE.md`).

- Commit: `88c67549b4d4bcaa41d395f0db5beaf90b2666cc`
- The files under `src/` are unmodified copies. To update, copy the same files from a newer commit
  and change the commit here.
- `autofill-utils.js` imports `processConfig` from DuckDuckGo's content-scope-scripts, which nothing
  here calls. `build.mjs` replaces that import with an empty function.
