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
import { resetNewChatStartForTests } from '@/hooks/use-new-chat-start'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import {
  ALL_HARNESS_CAPABILITIES,
  BUILT_IN_HARNESS,
  setHarnessCatalogForTests,
} from '@/lib/harnesses'
import { NewChatDialog } from './NewChatDialog'

const mocks = vi.hoisted(() => ({ call: vi.fn(), settings: vi.fn() }))
vi.mock('@/lib/models-catalog', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchHarnessModels: async () => ({
    providers: [],
    rows: ['astra', 'sol'].map((id) => ({
      id,
      provider: 'codex',
      display_name: id.toUpperCase(),
      supports_thinking: true,
      reasoning_efforts: [{ effort: 'low' }, { effort: 'high' }],
    })),
  }),
  subscribeHarnessModelChanges: async () => () => {},
}))
vi.mock('@/lib/backend/projects', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  getChatSettings: mocks.settings,
}))
vi.mock('@/lib/backend', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  getDefaultBackend: () => ({ id: 'real' }),
}))
vi.mock('@/lib/iii-client', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  getIiiClient: async () => ({
    browserId: 'tab',
    call: mocks.call,
    on: () => () => {},
    observe: () => () => {},
    addConnectionStateListener: () => () => {},
  }),
}))
vi.mock('./AgentProfilePicker', () => ({ AgentProfilePicker: () => null }))
vi.mock('./DirectoryPicker', () => ({ DirectoryPicker: () => null }))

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

const ASTRA = {
  harness: 'acp-codex',
  model: 'codex::astra',
  options: [{ id: 'effort', value: 'high' }],
}
const onCreate = vi.fn()
let root: Root
let host: HTMLDivElement
const settle = () =>
  act(async () => {
    for (let i = 0; i < 6; i++) await new Promise((done) => setTimeout(done, 0))
  })
const get = (selector: string) => {
  const found = document.querySelector<HTMLElement>(selector)
  if (!found) throw new Error(`${selector} is missing`)
  return found
}
const click = async (selector: string) => {
  await act(async () => get(selector).click())
  await settle()
}
async function show(answer: object) {
  mocks.call.mockImplementation(async (fn: string) =>
    fn === 'harness::new-chat-model' ? answer : {},
  )
  await act(async () =>
    root.render(
      <TooltipProvider>
        <NewChatDialog
          open
          onOpenChange={() => {}}
          modelOptions={[{ id: 'openai::own', label: 'Own' }]}
          catalogLoading={false}
          onCreate={onCreate}
        />
      </TooltipProvider>,
    ),
  )
  await settle()
}
async function create() {
  const field = get('textarea') as HTMLTextAreaElement
  await act(async () => {
    Object.getOwnPropertyDescriptor(
      HTMLTextAreaElement.prototype,
      'value',
    )?.set?.call(field, 'Go')
    field.dispatchEvent(new Event('input', { bubbles: true }))
  })
  const button = [...document.querySelectorAll('button')].find((one) =>
    /^create/i.test(one.textContent ?? ''),
  )
  await act(async () => button?.click())
  return onCreate.mock.lastCall?.[0]
}
const TRIGGER = '[data-model-picker-trigger]'

beforeEach(() => {
  localStorage.clear()
  onCreate.mockReset()
  resetNewChatStartForTests()
  const settings = {
    descriptions: { agent_writes: true },
    new_chats: { default: ASTRA, fallback: null },
  }
  mocks.settings.mockResolvedValue(settings)
  seedChatSettingsForTests(settings as never)
  setChatCapabilitiesForTests({ harnesses: true, chatSettings: true })
  setHarnessCatalogForTests({
    default: 'iii',
    harnesses: [
      BUILT_IN_HARNESS,
      {
        ...BUILT_IN_HARNESS,
        id: 'acp-codex',
        name: 'Codex',
        capabilities: ALL_HARNESS_CAPABILITIES,
      },
    ],
  })
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.replaceChildren()
  resetChatSettingsForTests()
  resetHarnessModelsForTests()
  setChatCapabilitiesForTests(null)
  setHarnessCatalogForTests(null)
})

it('opens on the default of any harness and hands it on', async () => {
  await show({ selection: ASTRA, source: 'global' })
  expect(get(TRIGGER).textContent).toContain('Astra')
  expect((await create())?.start).toEqual({
    from: { selection: ASTRA },
    picked: false,
  })
})

it('takes what the person picks instead', async () => {
  await show({ selection: ASTRA, source: 'global' })
  await click(TRIGGER)
  await click('[data-model-option="codex::sol"]')
  expect((await create())?.start).toEqual({
    from: { selection: { harness: 'acp-codex', model: 'codex::sol' } },
    picked: true,
  })
})

it('says when the fallback stands in, and goes back to the default', async () => {
  const sol = { harness: 'acp-codex', model: 'codex::sol' }
  await show({
    selection: sol,
    source: 'fallback',
    out_of_usage: {
      selection: ASTRA,
      name: 'Astra',
      using: 'Sol',
      provider: 'P',
    },
  })
  expect(get('[data-fallback-model-notice]').textContent).toContain('Using Sol')
  await click('[data-fallback-model-notice] button')
  expect(document.querySelector('[data-fallback-model-notice]')).toBeNull()
  expect((await create())?.start).toEqual({
    from: { selection: ASTRA },
    picked: true,
  })
})

it('is as before when nothing is set', async () => {
  await show({ selection: null, source: null, skipped: [] })
  expect(get(TRIGGER).textContent).toContain('Own')
  expect(await create()).toMatchObject({ model: 'openai::own' })
  expect(onCreate.mock.lastCall?.[0].start).toBeUndefined()
})
