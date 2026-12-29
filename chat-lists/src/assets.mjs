import { existsSync } from 'node:fs'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'

export const worker = 'chat-lists'
const contentId = `${worker}::ui-content`

// The console must receive both modules before it can run the script.
export const assets = [
  { file: 'list.js', kind: 'module' },
  { file: 'titles.js', kind: 'module' },
  { file: 'page.js', kind: 'script' },
]
const paths = new Map(assets.map(({ file }) => [`${worker}/${file}`, file]))

// The bundle keeps the assets beside index.mjs. Source runs use ui/dist.
const here = import.meta.dirname
const uiDir = existsSync(join(here, 'page.js')) ? here : join(here, '..', 'ui', 'dist')

export function registerAssets(iii, directory = uiDir) {
  iii.registerFunction(
    contentId,
    async ({ path }) => {
      const file = paths.get(path)
      if (!file) throw new Error(`Unknown chat list asset: ${path}`)
      return { content: await readFile(join(directory, file), 'utf8'), content_type: 'text/javascript' }
    },
    {
      description: 'Serve the chat list modules and the script that offers them.',
      metadata: { internal: true, trace_hidden: true },
      request_format: { type: 'object', properties: { path: { type: 'string' } }, required: ['path'] },
      response_format: {
        type: 'object',
        properties: { content: { type: 'string' }, content_type: { type: 'string' } },
        required: ['content', 'content_type'],
      },
    },
  )

  for (const { file, kind } of assets) {
    const path = `${worker}/${file}`
    const handle = iii.observe({ function_id: 'ade::ui::asset', args: { kind, path } }, contentId)
    handle.onStateChange((state, reason) => {
      if (state === 'error' && reason?.code !== 'UI_ASSET_SUPERSEDED') {
        console.warn(`Could not register ${path}: ${reason?.message ?? reason?.code ?? 'unknown error'}`)
      }
    })
  }
}
