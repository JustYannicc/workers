import { buildWorkerUi } from '@iii-dev/console-ui/build-worker-ui'
import { build } from 'esbuild'

await buildWorkerUi({ scope: 'browser', keyframePrefixes: ['br-ui-'], lint: { strict: true } })

// The sign-in form script, which src/logins.rs runs in a page. Its classifier is DuckDuckGo's
// (src/login-form/vendor), so the bundle carries their notice.
await build({
  entryPoints: ['src/login-form/index.js'],
  outfile: 'dist/login-form.js',
  bundle: true,
  minify: true,
  format: 'iife',
  globalName: 'iiiLoginForm',
  target: 'chrome120',
  banner: {
    js: '/*! Contains DuckDuckGo Autofill, Copyright (c) 2021 Duck Duck Go, Inc., Apache License 2.0, https://github.com/duckduckgo/duckduckgo-autofill */',
  },
  plugins: [
    {
      name: 'content-scope-scripts',
      setup(it) {
        const id = '@duckduckgo/content-scope-scripts/injected/src/utils'
        it.onResolve({ filter: new RegExp(`^${id}$`) }, () => ({ path: id, namespace: 'unused' }))
        it.onLoad({ filter: /.*/, namespace: 'unused' }, () => ({ contents: 'export const processConfig = () => ({})' }))
      },
    },
  ],
})
