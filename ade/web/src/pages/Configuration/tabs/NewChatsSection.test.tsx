// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import {
  resetChatSettingsForTests,
  seedChatSettingsForTests,
} from '@/hooks/use-chat-settings'
import { resetHarnessModelsForTests } from '@/hooks/use-harness-models'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import {
  ALL_HARNESS_CAPABILITIES,
  BUILT_IN_HARNESS,
  setHarnessCatalogForTests,
} from '@/lib/harnesses'
import type { NewChats } from '@/lib/new-chats'
import { NewChatsSection } from './NewChatsSection'

const mocks = vi.hoisted(() => ({
  models: vi.fn(),
  call: vi.fn(),
  gate: true,
  set: vi.fn(),
  get: vi.fn(),
}))
vi.mock('@/lib/models-catalog', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchHarnessModels: mocks.models,
  subscribeHarnessModelChanges: async () => () => {},
}))
vi.mock('@/lib/backend/projects', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  getChatSettings: mocks.get,
  setChatSettings: mocks.set,
}))
vi.mock('@/lib/backend', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  getDefaultBackend: () => ({ id: 'real' }),
}))
vi.mock('@/lib/conversations-context', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useConversationsCtxOptional: () => ({ approvalGateAvailable: mocks.gate }),
}))
vi.mock('@/lib/iii-client', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  getIiiClient: async () => ({
    browserId: 'tab',
    call: mocks.call,
    on: () => () => {},
    observe: () => () => {},
  }),
}))

vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
Element.prototype.scrollIntoView = () => {}
Element.prototype.scrollTo = () => {}
vi.stubGlobal(
  'ResizeObserver',
  class {
    observe() {}
    unobserve() {}
    disconnect() {}
  },
)

const row = (provider: string, id: string) => ({
  id,
  provider,
  display_name: id.toUpperCase(),
  supports_thinking: true,
  reasoning_efforts: [{ effort: 'low' }, { effort: 'high' }],
})
const SOL = { harness: 'iii', model: 'openai::sol' }
const base = { descriptions: { agent_writes: true } }

let host: HTMLDivElement
let root: Root
const settle = () =>
  act(async () => {
    for (let i = 0; i < 6; i++) await new Promise((done) => setTimeout(done, 0))
  })
async function show(new_chats?: NewChats, codexState = 'ready') {
  setHarnessCatalogForTests({
    default: 'iii',
    harnesses: [
      BUILT_IN_HARNESS,
      {
        ...BUILT_IN_HARNESS,
        id: 'acp-codex',
        name: 'Codex',
        state: codexState as 'ready',
        detail: codexState === 'ready' ? undefined : 'Sign in first',
        capabilities: ALL_HARNESS_CAPABILITIES,
      },
    ],
  })
  const settings = new_chats ? { ...base, new_chats } : base
  mocks.get.mockResolvedValue(settings)
  seedChatSettingsForTests(settings)
  await act(async () =>
    root.render(
      <TooltipProvider>
        <NewChatsSection />
      </TooltipProvider>,
    ),
  )
  await settle()
}
const get = (selector: string) => {
  const found = document.querySelector<HTMLElement>(selector)
  if (!found) throw new Error(`${selector} is missing`)
  return found
}
const click = async (selector: string) => {
  await act(async () => get(selector).click())
  await settle()
}
const TRIGGER = '#settings-general-default-model [data-model-picker-trigger]'

beforeEach(() => {
  mocks.call.mockReset().mockResolvedValue({ person_only: [], harnesses: [] })
  mocks.set.mockReset().mockImplementation(async ({ new_chats }) => ({
    ...base,
    new_chats: { default: null, fallback: null, ...new_chats },
  }))
  mocks.models.mockImplementation(async (harness: string) => ({
    providers: [],
    rows:
      harness === 'iii'
        ? [row('openai', 'sol'), row('openai', 'luna')]
        : [row('codex', 'astra')],
  }))
  setChatCapabilitiesForTests({ harnesses: true, chatSettings: true })
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  resetChatSettingsForTests()
  resetHarnessModelsForTests()
  setChatCapabilitiesForTests(null)
  setHarnessCatalogForTests(null)
})

it('does not show on a harness that keeps no default', async () => {
  await show()
  expect(host.textContent).toBe('')
})

it('says automatic, and stores a model of any harness with its level', async () => {
  await show({ default: null, fallback: null })
  expect(get(TRIGGER).textContent).toContain('Automatic')
  await click(TRIGGER)
  await click('[data-model-picker-sidebar] button[aria-label^="Codex"]')
  await click('[data-model-option="codex::astra"]')
  expect(mocks.set).toHaveBeenLastCalledWith({
    new_chats: { default: { harness: 'acp-codex', model: 'codex::astra' } },
  })
  await click('[data-effort-level="High"]')
  expect(mocks.set).toHaveBeenLastCalledWith({
    new_chats: {
      default: {
        harness: 'acp-codex',
        model: 'codex::astra',
        options: [{ id: 'effort', value: 'high' }],
      },
    },
  })
})

it('keeps the new model when a pick changes model and level at once', async () => {
  await show({
    default: { ...SOL, options: [{ id: 'effort', value: 'high' }] },
    fallback: null,
  })
  await click(TRIGGER)
  await click('[data-model-option="openai::luna"]')
  const { default: stored } = mocks.set.mock.lastCall?.[0].new_chats ?? {}
  expect(stored).toEqual({ harness: 'iii', model: 'openai::luna' })
})

it('goes back to automatic with one click', async () => {
  await show({ default: SOL, fallback: null })
  await click('[aria-label="Reset model"]')
  expect(mocks.set).toHaveBeenCalledWith({ new_chats: { default: null } })
  expect(document.querySelector('[aria-label="Reset model"]')).toBeNull()
})

it('keeps showing a model that can’t run, and says why', async () => {
  await show({ default: { ...SOL, model: 'openai::gone' }, fallback: null })
  expect(host.textContent).toContain('iii doesn’t offer this model now.')
  await show(
    {
      default: { harness: 'acp-codex', model: 'codex::astra' },
      fallback: null,
    },
    'sign_in',
  )
  expect(host.textContent).toContain('Codex: Sign in first')
})

it('says what the harness refused, and shows what was there', async () => {
  await show({ default: SOL, fallback: null })
  mocks.set.mockRejectedValueOnce({ code: 'bad_setting', message: 'No' })
  await click('[aria-label="Reset model"]')
  expect(get('[role="alert"]').textContent).toBe('Not saved: No')
  expect(get(TRIGGER).textContent).toContain('Sol')
})

it('says when others do not get the level, and only then', async () => {
  const line = 'Schedules and chats started by agents'
  await show({ default: SOL, fallback: null })
  expect(host.textContent).not.toContain(line)
  mocks.call.mockResolvedValue({ person_only: ['mode', 'effort'] })
  await show({
    default: { ...SOL, options: [{ id: 'effort', value: 'high' }] },
    fallback: null,
  })
  expect(host.textContent).toContain(line)
  // Nothing set: nothing to say.
  await show({ default: null, fallback: null })
  expect(host.textContent).not.toContain(line)
})

it('asks again once the harness has stored the pick', async () => {
  await show({ default: SOL, fallback: null })
  let store!: () => void
  mocks.set.mockImplementationOnce(
    ({ new_chats }) =>
      new Promise((done) => {
        store = () => {
          mocks.call.mockResolvedValue({ person_only: ['effort'] })
          done({ ...base, new_chats: { fallback: null, ...new_chats } })
        }
      }),
  )
  await click(TRIGGER)
  await click('[data-effort-level="High"]')
  expect(host.textContent).not.toContain('Schedules and chats')
  await act(async () => store())
  await settle()
  expect(host.textContent).toContain('Schedules and chats')
})

it('says what the fallback costs, and when it is not taken', async () => {
  const priced = { ...row('openai', 'sol'), priced: true }
  mocks.models.mockImplementation(async (harness: string) => ({
    providers: [],
    rows: harness === 'iii' ? [priced] : [row('codex', 'astra')],
  }))
  const astra = { harness: 'acp-codex', model: 'codex::astra' }
  const perUse = 'Runs on an API key and costs per use.'
  await show({ default: astra, fallback: SOL })
  expect(host.textContent).toContain(perUse)
  // The same model on a plan somebody signed in with.
  mocks.call.mockResolvedValue({ harnesses: [{ runs: ['openai'] }] })
  await show({ default: astra, fallback: null })
  await show({ default: astra, fallback: SOL })
  expect(host.textContent).not.toContain(perUse)
  // A harness that doesn't go by the chat's level.
  await show({ default: SOL, fallback: astra })
  expect(host.textContent).toContain('Only used in chats on Full: Codex')
  mocks.gate = false
  await show({ default: SOL, fallback: astra })
  expect(host.textContent).toContain('Not used here: Codex doesn’t follow')
  mocks.gate = true
  await show({ default: astra, fallback: astra })
  expect(host.textContent).not.toContain('Only used in chats on Full')
  await show({ default: null, fallback: astra })
  expect(host.textContent).toContain('Only counts where a default model is set')
})
