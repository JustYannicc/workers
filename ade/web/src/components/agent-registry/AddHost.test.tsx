// @vitest-environment jsdom

import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import {
  BUILT_IN_HARNESS,
  type HarnessEntry,
  setHarnessCatalogForTests,
} from '@/lib/harnesses'
import {
  type ModelLibraryRequest,
  onModelLibraryRequest,
} from '@/lib/model-library/open'
;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

const engine = vi.hoisted(() => ({ calls: [] as string[] }))
const ROW = { version: '1.0.0', description: '', authors: [], npm: false }
const LIST = ['aaa', 'gemini', 'opencode'].map((id) => ({
  ...ROW,
  id,
  name: id.toUpperCase(),
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    call: async (fn: string, payload: { search?: string }) => {
      engine.calls.push(fn)
      if (fn === 'acp-client::registry::list')
        return {
          agents: LIST.filter((a) => a.id.includes(payload.search ?? '')),
        }
      if (fn === 'acp-client::registry::installed')
        return { agents: [], installs: [] }
      if (fn === 'acp-client::agents::list')
        return {
          agents: [
            {
              agent: 'grok',
              harness: 'acp-grok',
              name: 'Grok',
              can_sign_in: true,
            },
          ],
        }
      throw new Error(`no ${fn} in tests`)
    },
  }),
}))
vi.mock('@/lib/registry-search', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  readRegistrySearch: async () => 'automatic',
}))
vi.mock('@/lib/workers-registry', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchRegistryProviders: async () => [
    { name: 'provider-deepseek', version: '1.0.0', description: 'DeepSeek' },
  ],
}))
vi.mock('@/components/chat/AcpSignInDialog', () => ({
  AcpSignInDialog: ({ target }: { target: { name: string } }) => (
    <div data-sign-in>{target.name}</div>
  ),
}))

import { AddHost } from './AddHost'

const harness = (more: Partial<HarnessEntry>): HarnessEntry => ({
  ...BUILT_IN_HARNESS,
  ...more,
})
let root: Root
let host: HTMLElement
const onClose = vi.fn()

async function render(open = true) {
  await act(async () =>
    root.render(
      <TooltipProvider>
        <AddHost open={open} onClose={onClose} />
      </TooltipProvider>,
    ),
  )
  await act(async () => new Promise((resolve) => setTimeout(resolve, 20)))
}
const groups = () =>
  [...document.querySelectorAll('[role=dialog] section[aria-labelledby]')]
    .filter((group) => !group.hasAttribute('hidden'))
    .map((group) => group.querySelector('h3')?.textContent)
const rowsOf = () =>
  [...document.querySelectorAll('[data-registry-agent]')].map((row) =>
    row.getAttribute('data-registry-agent'),
  )
async function click(name: string) {
  const button = [...document.querySelectorAll('button')].find(
    (b) => (b.getAttribute('aria-label') ?? b.textContent) === name,
  )
  if (!button) throw new Error(`no ${name}`)
  await act(async () => button.click())
}
async function type(words: string) {
  const field = document.querySelector<HTMLInputElement>('[role=dialog] input')
  if (!field) throw new Error('no search')
  await act(async () => {
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      'value',
    )?.set?.call(field, words)
    field.dispatchEvent(new Event('input', { bubbles: true }))
  })
  await act(async () => new Promise((resolve) => setTimeout(resolve, 400)))
}

beforeEach(() => {
  engine.calls = []
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
  setChatCapabilitiesForTests({
    harnesses: true,
    agentSignIn: true,
    agentRegistry: true,
  })
  setHarnessCatalogForTests({
    default: 'iii',
    harnesses: [
      BUILT_IN_HARNESS,
      harness({ id: 'acp-grok', name: 'Grok', state: 'sign_in' }),
      harness({ id: 'acp-omp', name: 'omp', state: 'ready' }),
    ],
  })
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  document.body.innerHTML = ''
  setChatCapabilitiesForTests(null)
  setHarnessCatalogForTests(null)
  vi.clearAllMocks()
})

it('has what is here first, then main agents, providers and the rest', async () => {
  await render()
  expect(groups()).toEqual([
    'On this computer, not ready yet',
    'Agents',
    'Model providers, for iii’s own chats',
    'More agents',
  ])
  // One that is ready is in the picker already.
  expect(rowsOf()).toEqual(['acp-grok', 'opencode', 'gemini'])
  await click('Show 1 more from the ACP registry')
  expect(rowsOf()).toContain('aaa')
})

it('searches all of it at once', async () => {
  await render()
  await type('aaa')
  expect(rowsOf()).toEqual(['aaa'])
  expect(groups()).toEqual(['Agents'])
  await type('deepseek')
  expect(groups()).toEqual(['Model providers, for iii’s own chats'])
  expect(document.body.textContent).toContain('provider-deepseek')
  await type('nothing like it')
  expect(groups()).toEqual([])
  expect(document.body.textContent).toContain('Nothing fits')
})

it('signs in to an agent that waits, also once it is closed', async () => {
  await render()
  await click('Sign in to Grok')
  expect(onClose).toHaveBeenCalled()
  await render(false)
  expect(document.querySelector('[role=dialog]')).toBeNull()
  expect(document.querySelector('[data-sign-in]')?.textContent).toBe('Grok')
})

it('leads to the providers one has', async () => {
  const asked: ModelLibraryRequest[] = []
  const off = onModelLibraryRequest((request) => asked.push(request))
  await render()
  await click('Those you have')
  off()
  expect(asked).toEqual([{ view: 'library' }])
})

it('has only providers without a worker that installs agents', async () => {
  setChatCapabilitiesForTests({ harnesses: false })
  await render()
  expect(groups()).toEqual(['Model providers, for iii’s own chats'])
  expect(engine.calls.filter((fn) => fn.startsWith('acp-client'))).toEqual([])
})
