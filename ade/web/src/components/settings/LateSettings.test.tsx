// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

const answers = vi.hoisted(() => ({
  next: [] as (() => Promise<object>)[],
  retry: vi.fn(async () => undefined),
}))
vi.mock('@/lib/reload-on-stale-chunk', () => ({
  handlingFailure: () => answers.next.shift()?.(),
  reloadIfStale: async () => undefined,
  reloadToRetry: answers.retry,
}))
;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

const here = async () => ({
  ConfigurationOverlay: () => <main>the settings</main>,
})
const gone = async () => {
  throw new TypeError('Failed to fetch')
}

let root: Root
let host: HTMLElement
const onClose = vi.fn()
beforeEach(() => {
  vi.resetModules()
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  answers.next = []
  vi.clearAllMocks()
})

async function open() {
  const { LateSettings } = await import('./LateSettings')
  await act(async () =>
    root.render(
      <LateSettings
        theme="system"
        onThemeChange={() => {}}
        onDirtyChange={() => {}}
        tryNavigate={() => true}
        onClose={onClose}
      />,
    ),
  )
}
const press = (name: string) =>
  act(async () =>
    [...document.querySelectorAll('button')]
      .find(({ textContent }) => textContent === name)
      ?.click(),
  )

it('opens once its file is here', async () => {
  answers.next = [here]
  await open()
  expect(document.body.textContent).toContain('the settings')
})

it('says when the file did not come, and tries again', async () => {
  answers.next = [gone, here]
  await open()
  expect(document.body.textContent).toContain('Settings could not be loaded')
  await press('Try again')
  expect(document.body.textContent).toContain('the settings')
})

it('can be closed when the file did not come', async () => {
  answers.next = [gone]
  await open()
  await press('Close')
  expect(onClose).toHaveBeenCalledOnce()
})
