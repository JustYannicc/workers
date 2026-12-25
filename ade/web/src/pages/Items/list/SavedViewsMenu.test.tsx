// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { SavedViewsMenu } from './SavedViewsMenu'
import { defaultView, type View } from './view'
;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

interface Kept {
  kind: string
  id: string
  name: string
  view: object
}
const server = vi.hoisted(() => ({ views: [] as Kept[], down: false }))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    call: async (fn: string, input: Kept) => {
      const name = fn.replace('ade::saved-views::', '')
      if (name === 'list')
        return { views: server.views.filter(({ kind }) => kind === input.kind) }
      if (server.down) throw new Error('the saved views can’t be written')
      const others = server.views.filter(({ id }) => id !== input.id)
      server.views = name === 'save' ? [...others, input] : others
      return { ok: true }
    },
  }),
}))

let root: Root
const onApply = vi.fn()
const settle = () => act(() => new Promise((done) => setTimeout(done, 20)))
const shown = () => document.body.textContent ?? ''

beforeEach(() => {
  server.views = []
  server.down = false
  onApply.mockClear()
  root = createRoot(document.body.appendChild(document.createElement('div')))
})
afterEach(() => {
  act(() => root.unmount())
  document.body.replaceChildren()
})

async function show(view: View) {
  await act(async () =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <SavedViewsMenu kind="issue" view={view} onApply={onApply} />
      </QueryClientProvider>,
    ),
  )
  await settle()
}
async function openMenu() {
  const button = document.querySelector('button[aria-label^="Saved views"]')
  await act(async () => {
    button?.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }),
    )
  })
  await settle()
}
async function pick(words: string) {
  const entry = [
    ...document.querySelectorAll<HTMLElement>('[role="menuitem"]'),
  ].find((one) => one.textContent?.includes(words))
  if (!entry) throw new Error(`no entry "${words}" in: ${shown()}`)
  await act(async () => entry.click())
  await settle()
}

it('has the views of the server, also one from an older console', async () => {
  server.views = [
    { kind: 'issue', id: 'a', name: 'Bugs', view: { query: 'label:bug' } },
    { kind: 'pull_request', id: 'b', name: 'Not here', view: {} },
  ]
  await show(defaultView('issue'))
  await openMenu()
  expect(shown()).not.toContain('Not here')
  await pick('Bugs')
  expect(onApply).toHaveBeenCalledWith({
    ...defaultView('issue'),
    query: 'label:bug',
  })
})

it('says it when a view could not be deleted, and keeps it', async () => {
  const view = defaultView('issue')
  server.views = [{ kind: 'issue', id: 'a', name: 'Usual', view }]
  await show(view)
  await openMenu()
  server.down = true
  await pick('Delete')
  expect(shown()).toContain('can’t be written')
  server.down = false
  await pick('Delete')
  expect(server.views).toEqual([])
  await openMenu()
  expect(shown()).not.toContain('Usual')
})
