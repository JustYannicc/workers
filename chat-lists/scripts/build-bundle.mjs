import { copyFile, readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { build } from 'esbuild'
import { assets } from '../src/assets.mjs'

const root = join(import.meta.dirname, '..')
const out = join(root, 'dist', 'bundle')

// The bundled SDK no longer has its package.json beside it.
const inlineSdkVersion = {
  name: 'inline-sdk-version',
  setup(builder) {
    builder.onLoad({ filter: /iii-sdk[\\/]dist[\\/]index\.mjs$/ }, async ({ path }) => {
      const { version } = JSON.parse(await readFile(join(root, 'node_modules/iii-sdk/package.json'), 'utf8'))
      const source = await readFile(path, 'utf8')
      const lookup = /createRequire\(\s*import\.meta\.url\s*\)\s*\(\s*["']\.\.\/package\.json["']\s*\)/g
      const contents = source.replace(lookup, JSON.stringify({ version }))
      if (contents === source) throw new Error('Could not find the iii-sdk version lookup')
      return { contents, loader: 'js' }
    })
  },
}

await build({
  entryPoints: [join(root, 'src/index.mjs')],
  outfile: join(out, 'index.mjs'),
  bundle: true,
  platform: 'node',
  format: 'esm',
  target: 'node22',
  legalComments: 'none',
  external: ['fsevents'],
  banner: { js: "import{createRequire as __iiiCR}from'module';const require=__iiiCR(import.meta.url);" },
  define: { 'process.env.NODE_ENV': '"production"' },
  plugins: [inlineSdkVersion],
  logLevel: 'info',
})

for (const { file } of assets) {
  await copyFile(join(root, 'ui/dist', file), join(out, file))
}
