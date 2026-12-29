import assert from 'node:assert/strict'
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { registerAssets } from '../src/assets.mjs'

function register(directory) {
  const functions = []
  const observers = []
  registerAssets(
    {
      registerFunction: (id, handler, options) => functions.push({ id, handler, options }),
      observe(source, target) {
        observers.push({ source, target })
        return { onStateChange() {} }
      },
    },
    directory,
  )
  assert.equal(functions.length, 1)
  return { ...functions[0], observers }
}

test('one internal function serves the two modules before the script, without waiting for the ADE', () => {
  const { id, options, observers } = register()
  assert.equal(id, 'chat-lists::ui-content')
  assert.equal(options.metadata.internal, true)
  assert.deepEqual(options.request_format.required, ['path'])
  assert.deepEqual(options.response_format.required, ['content', 'content_type'])
  assert.deepEqual(
    observers,
    [
      ['module', 'chat-lists/list.js'],
      ['module', 'chat-lists/titles.js'],
      ['script', 'chat-lists/page.js'],
    ].map(([kind, path]) => ({ source: { function_id: 'ade::ui::asset', args: { kind, path } }, target: id })),
  )
})

test('the content function serves the requested file and rejects unknown paths', async (t) => {
  const directory = await mkdtemp(join(tmpdir(), 'chat-lists-'))
  t.after(() => rm(directory, { recursive: true, force: true }))
  const { handler } = register(directory)
  for (const file of ['list.js', 'titles.js', 'page.js']) {
    const content = `export default "${file}"`
    await writeFile(join(directory, file), content)
    assert.deepEqual(await handler({ path: `chat-lists/${file}` }), { content, content_type: 'text/javascript' })
  }
  for (const path of ['list.js', 'other/page.js', 'chat-lists/../page.js', 'chat-lists/unknown.js']) {
    await assert.rejects(handler({ path }), /Unknown chat list asset/)
  }
})
