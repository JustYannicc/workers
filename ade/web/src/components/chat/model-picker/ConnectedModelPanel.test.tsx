// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { resetHarnessModelsForTests } from '@/hooks/use-harness-models'
import { ALL_HARNESS_CAPABILITIES, type HarnessEntry } from '@/lib/harnesses'
import { loadPinnedModels, savePinnedModels } from '@/lib/pinned-models'
import { GENERAL_ANCHOR } from '@/pages/Configuration/lib/general-settings-index'
import type { ModelOption } from '@/types/chat'
import {
  ConnectedModelPanel,
  type ConnectedModelPanelProps,
} from './ConnectedModelPanel'
import type { HarnessChoice } from './types'

const mocks = vi.hoisted(() => ({ settings: vi.fn() }))
vi.mock('@/lib/models-catalog', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/lib/models-catalog')>()),
  fetchHarnessModels: async (id: string) => {
    if (id === 'broken') throw new Error('not running')
    return {
      providers: [{ id: 'agent', display_name: 'Agent', available: true }],
      rows: ['astra', 'comet'].map((name) => ({
        id: name,
        provider: 'agent',
        display_name: name,
        supports_thinking: true,
        reasoning_efforts: [{ effort: 'low' }, { effort: 'high' }],
      })),
    }
  },
  subscribeHarnessModelChanges: async () => () => {},
}))
vi.mock('@/pages/Configuration/lib/reveal-general-row', () => ({
  openGeneralSettingsRow: mocks.settings,
}))
vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
Element.prototype.scrollIntoView = () => {}

const harness = (id: string, name: string, over = {}): HarnessEntry => ({
  id,
  name,
  description: '',
  worker: id,
  state: 'ready',
  capabilities: ALL_HARNESS_CAPABILITIES,
  ...over,
})
const EFFORTS = [{ effort: 'low' }, { effort: 'high' }]
const options: ModelOption[] = [
  {
    id: 'openai::luna',
    label: 'luna',
    supportsThinking: true,
    reasoningEfforts: EFFORTS,
  },
  { id: 'openai::plain', label: 'plain' },
  { id: 'openai::relic', label: 'relic', older: true },
]
const providers = [
  {
    id: 'openai',
    display_name: 'OpenAI',
    supports_model_listing: true,
    configured: true,
    available: true,
  },
]

let root: Root
let host: HTMLDivElement
const onChange = vi.fn()
const onThinkingLevelChange = vi.fn()
const onClose = vi.fn()
const onPick = vi.fn(() => ({ asks: false }))
const choice = (over: Partial<HarnessChoice> = {}): HarnessChoice => ({
  entries: [
    harness('iii', 'iii'),
    harness('codex', 'Codex'),
    harness('grok', 'Grok', { state: 'sign_in', detail: 'Sign in first' }),
  ],
  reasonFor: (entry) =>
    entry.state === 'ready' ? null : (entry.detail ?? null),
  noteFor: () => null,
  onPick,
  onOpen: vi.fn(),
  ...over,
})

async function open(props: Partial<ConnectedModelPanelProps> = {}) {
  await act(async () =>
    root.render(
      <TooltipProvider>
        <ConnectedModelPanel
          value="openai::luna"
          options={options}
          providers={providers}
          choice={choice()}
          thinkingLevel="high"
          onChange={onChange}
          onThinkingLevelChange={onThinkingLevelChange}
          onClose={onClose}
          {...props}
        />
      </TooltipProvider>,
    ),
  )
}
const get = (selector: string) => {
  const found = host.querySelector<HTMLElement>(selector)
  if (!found) throw new Error(`${selector} is missing`)
  return found
}
const click = (selector: string) => act(async () => get(selector).click())
const tab = (id: string) => click(`[data-rail-tab="${id}"]`)
const search = () => get('input[role="combobox"]') as HTMLInputElement
const type = (text: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      'value',
    )?.set?.call(search(), text)
    search().dispatchEvent(new Event('input', { bubbles: true }))
  })
const press = (key: string, over: KeyboardEventInit = {}) =>
  act(async () => {
    const target = document.activeElement ?? search()
    target.dispatchEvent(
      new KeyboardEvent('keydown', { key, bubbles: true, ...over }),
    )
  })
const rows = () =>
  [...host.querySelectorAll('[data-model-row]')].map((row) =>
    row.getAttribute('data-model-row'),
  )

beforeEach(() => {
  localStorage.clear()
  savePinnedModels([])
  resetHarnessModelsForTests()
  vi.clearAllMocks()
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
})

describe('harnesses down the left', () => {
  it('opens on the chat’s harness, and on the favorites once there are any', async () => {
    await open()
    expect(rows()[0]).toBe('list/iii/openai::luna')
    await act(async () => root.unmount())
    savePinnedModels([
      { id: 'agent::comet', effort: 'high', harness: 'codex' },
      { id: 'openai::luna', effort: 'low', harness: 'iii' },
    ])
    root = createRoot(host)
    await open()
    expect(rows()).toEqual([
      'favorite/codex/agent::comet',
      'favorite/iii/openai::luna',
    ])
  })

  it('only shows a harness until one of its models is picked', async () => {
    await open()
    await tab('codex')
    expect(rows()).toEqual([
      'list/codex/agent::astra',
      'list/codex/agent::comet',
    ])
    expect(onPick).not.toHaveBeenCalled()
    await click('[data-model-option="agent::comet"]')
    expect(onPick).toHaveBeenCalledWith(
      expect.objectContaining({ id: 'codex' }),
      'agent::comet',
      'default',
    )
    expect(onChange).not.toHaveBeenCalled()
  })

  it('says before the click that a pick hands the chat over', async () => {
    await open({
      choice: choice({
        noteFor: (entry) => `Goes on in ${entry?.name ?? 'the other one'}`,
      }),
    })
    expect(host.querySelector('[data-harness-note]')).toBeNull()
    await tab('codex')
    expect(get('[data-harness-note]').textContent).toBe('Goes on in Codex')
    // Several harnesses in one list: a search, and the favorites.
    await type('luna')
    expect(host.querySelector('[data-harness-note]')).toBeNull()
    await type('astra')
    expect(get('[data-harness-note]').textContent).toBe(
      'Goes on in the other one',
    )
    await click('[data-model-star]')
    await tab(':favorites')
    expect(rows()).toEqual(['favorite/codex/agent::astra'])
    expect(get('[data-harness-note]').textContent).toBe(
      'Goes on in the other one',
    )
  })

  it('says why a chat can’t go there, and picks nothing', async () => {
    const reasonFor = () => 'This chat can’t switch yet'
    await open({ choice: choice({ reasonFor }) })
    await tab('codex')
    expect(get('[data-harness-note]').textContent).toContain('can’t switch yet')
    await click('[data-model-option="agent::astra"]')
    expect(onPick).not.toHaveBeenCalled()
  })

  it('answers a search without a match, whatever tab it started on', async () => {
    await open({
      choice: choice({
        entries: [
          harness('iii', 'iii'),
          harness('bare', 'Bare', {
            capabilities: { ...ALL_HARNESS_CAPABILITIES, model: false },
          }),
        ],
      }),
    })
    await tab('bare')
    await type('nothing here')
    expect(host.querySelector('[data-harness-row]')).toBeNull()
    expect(host.textContent).toContain('No model matches “nothing here”.')
  })

  it('says what is wrong with the chat’s own harness, over its models', async () => {
    const entries = [
      harness('iii', 'iii'),
      harness('codex', 'Codex', { state: 'sign_in', detail: 'Sign in first' }),
    ]
    await open({ harness: 'codex', choice: choice({ entries }) })
    await tab('codex')
    expect(rows()).toHaveLength(3)
    expect(get('[data-harness-note]').textContent).toBe('Codex: Sign in first')
  })

  it('goes back to the chat’s harness when the one on screen is gone', async () => {
    await open()
    await tab('codex')
    await open({ choice: choice({ entries: [harness('iii', 'iii')] }) })
    expect(rows()[0]).toBe('list/iii/openai::luna')
  })

  it('leads a signed-out harness to its settings', async () => {
    await open()
    await tab('grok')
    expect(get('[data-harness-note]').textContent).toContain('Sign in first')
    const button = [...host.querySelectorAll('button')].find(
      (el) => el.textContent === 'Harness settings',
    )
    await act(async () => button?.click())
    expect(mocks.settings).toHaveBeenCalledWith([GENERAL_ANCHOR.harnesses])
  })

  it('lets a chat leave a harness whose models are still loading', async () => {
    await open({
      harness: 'iii',
      value: null,
      options: [],
      loading: true,
    })
    await tab('codex')
    await click('[data-model-option="agent::comet"]')
    expect(onPick).toHaveBeenCalled()
  })

  it('marks nothing for a chat whose harness chooses its own model', async () => {
    savePinnedModels([
      { id: 'agent::comet', effort: 'default', harness: 'codex' },
    ])
    const bare = harness('bare', 'Bare', {
      capabilities: { ...ALL_HARNESS_CAPABILITIES, model: false },
    })
    await open({
      harness: 'bare',
      value: null,
      options: [],
      choice: choice({ entries: [bare, harness('codex', 'Codex')] }),
    })
    act(() => search().focus())
    await press('Enter')
    expect(onPick).not.toHaveBeenCalled()
    await tab('bare')
    expect(host.textContent).toContain('Bare chooses its own model.')
  })

  it('offers a harness that chooses its own model as such', async () => {
    const own = harness('bare', 'Bare', {
      capabilities: { ...ALL_HARNESS_CAPABILITIES, model: false },
    })
    await open({ choice: choice({ entries: [harness('iii', 'iii'), own] }) })
    await tab('bare')
    await click('[data-harness-row="bare"]')
    expect(onPick).toHaveBeenCalledWith(own, null, 'default')
  })
})

describe('what opens with nothing chosen yet', () => {
  it('marks no favorite when the chat’s model is none: Enter changes nothing', async () => {
    savePinnedModels([
      { id: 'openai::plain', effort: 'default', harness: 'iii' },
    ])
    await open()
    act(() => search().focus())
    await press('Enter')
    expect(onChange).not.toHaveBeenCalled()
    // Right goes to the levels of the chat's model, and Down starts the walk.
    await press('ArrowRight')
    expect(document.activeElement?.getAttribute('data-effort-level')).toBe(
      'high',
    )
    await press('ArrowLeft')
    await press('ArrowDown')
    await press('Enter')
    expect(onChange).toHaveBeenCalledWith('openai::plain', 'default')
  })

  it('shows a star given on another tab right away', async () => {
    await open()
    await click('[data-model-star]')
    await tab(':favorites')
    expect(rows()).toHaveLength(1)
  })

  it('starring a model does not make up for a missing key', async () => {
    savePinnedModels([
      { id: 'openai::plain', effort: 'default', harness: 'iii' },
    ])
    const keyless = {
      ...providers[0],
      configured: false,
      credential_env_var: 'OPENAI_API_KEY',
    }
    await open({ providers: [keyless] })
    expect(get('[data-model-option="openai::plain"]').title).toContain(
      'OpenAI has to be set up first.',
    )
    await click('[data-model-option="openai::plain"]')
    expect(onChange).not.toHaveBeenCalled()
  })

  it('marks the first match that can be picked', async () => {
    savePinnedModels([
      { id: 'agent::astra', effort: 'default', harness: 'codex' },
    ])
    const twin = { id: 'openai::astra', label: 'astra' }
    await open({
      options: [...options, twin],
      choice: choice({ reasonFor: () => 'This chat can’t switch yet' }),
    })
    await type('astra')
    expect(rows()[0]).toBe('search/codex/agent::astra')
    act(() => search().focus())
    await press('Enter')
    expect(onChange).toHaveBeenCalledWith('openai::astra', 'default')
  })

  it('says that a harness did not answer, instead of offering it bare', async () => {
    const entries = [harness('iii', 'iii'), harness('broken', 'Broken')]
    await open({ choice: choice({ entries }) })
    await tab('broken')
    expect(host.textContent).toContain('Broken did not answer')
    expect(host.querySelector('[data-harness-row]')).toBeNull()
  })

  it('keeps an older model in the fold when it is picked or starred there', async () => {
    await open()
    await click('[data-model-row="older"]')
    const before = rows()
    await act(async () =>
      get('[data-model-row="list/iii/openai::relic"]')
        .parentElement?.querySelector<HTMLElement>('[data-model-star]')
        ?.click(),
    )
    await open({ value: 'openai::relic' })
    expect(rows()).toEqual(before)
  })
})

describe('the effort beside the models', () => {
  it('gives a model its effort back after a look at another', async () => {
    const other = { ...options[0], id: 'openai::sol', label: 'sol' }
    const props = { options: [...options, other] }
    await open(props)
    await click('[data-model-option="openai::sol"]')
    expect(onChange).toHaveBeenLastCalledWith('openai::sol', 'default')
    await open({ ...props, value: 'openai::sol', thinkingLevel: 'default' })
    await click('[data-model-option="openai::luna"]')
    expect(onChange).toHaveBeenLastCalledWith('openai::luna', 'high')
  })

  it('keeps the focus on the check mark when the effort comes later', async () => {
    const other = { ...options[0], id: 'openai::sol', label: 'sol' }
    const props = { options: [...options, other] }
    await open(props)
    await click('[data-model-option="openai::sol"]')
    await open({ ...props, value: 'openai::sol', thinkingLevel: 'high' })
    await open({ ...props, value: 'openai::sol', thinkingLevel: 'default' })
    expect(document.activeElement?.getAttribute('data-effort-level')).toBe(
      'default',
    )
  })

  it('takes nothing else while the chat checks the picked model', async () => {
    const other = { ...options[0], id: 'openai::sol', label: 'sol' }
    const props = { options: [...options, other] }
    await open(props)
    await click('[data-model-option="openai::sol"]')
    await open({ ...props, switching: true })
    expect(host.textContent).toContain('Checking whether this chat fits')
    await click('[data-model-option="openai::plain"]')
    expect(onChange).toHaveBeenCalledTimes(1)
    expect(onClose).not.toHaveBeenCalled()
    await open({ ...props, switching: true, phone: true })
    expect(host.textContent).toContain('Checking whether this chat fits')
    await open({ ...props, switching: true })
    await open({ ...props, value: 'openai::sol' })
    expect(document.activeElement?.hasAttribute('data-effort-level')).toBe(true)
  })

  it('leaves the focus with somebody who went on searching meanwhile', async () => {
    const other = { ...options[0], id: 'openai::sol', label: 'sol' }
    const props = { options: [...options, other] }
    await open(props)
    await click('[data-model-option="openai::sol"]')
    act(() => search().focus())
    await type('lu')
    await open({ ...props, value: 'openai::sol' })
    expect(document.activeElement).toBe(search())
  })

  it('does not close a picker that was opened again before the refusal', async () => {
    let refuse: (accepted: boolean) => void = () => {}
    onChange.mockReturnValueOnce(
      new Promise<boolean>((resolve) => {
        refuse = resolve
      }),
    )
    await open({ value: 'openai::plain', thinkingLevel: 'default' })
    await click('[data-model-option="openai::luna"]')
    await act(async () => root.unmount())
    root = createRoot(host)
    await open()
    await act(async () => refuse(false))
    expect(onClose).not.toHaveBeenCalled()
  })

  it('closes when the host refuses the model', async () => {
    onChange.mockResolvedValueOnce(false)
    await open({ value: 'openai::plain', thinkingLevel: 'default' })
    await click('[data-model-option="openai::luna"]')
    expect(onClose).toHaveBeenCalled()
    expect(onThinkingLevelChange).not.toHaveBeenCalled()
  })

  it('stays open after a pick and moves on to the levels', async () => {
    await open({ value: 'openai::plain', thinkingLevel: 'default' })
    await click('[data-model-option="openai::luna"]')
    expect(onChange).toHaveBeenCalledWith('openai::luna', 'default')
    expect(onClose).not.toHaveBeenCalled()
    // Not before the chat has the model: a host may take its time, or refuse.
    expect(document.activeElement?.hasAttribute('data-effort-level')).toBe(
      false,
    )
    await open({ value: 'openai::luna', thinkingLevel: 'low' })
    expect(document.activeElement?.getAttribute('data-effort-level')).toBe(
      'low',
    )
    expect(onClose).not.toHaveBeenCalled()
  })

  it('says what Default stands for where the catalog knows', async () => {
    const reasoningEfforts = [
      { effort: 'low' },
      { effort: 'high', default: true },
    ]
    await open({ options: [{ ...options[0], reasoningEfforts }] })
    expect(get('[data-effort-level="default"]').textContent).toBe(
      'Default (High)',
    )
  })

  it('closes after a model without levels', async () => {
    await open()
    await click('[data-model-option="openai::plain"]')
    expect(onClose).toHaveBeenCalled()
  })

  it('keeps the chat’s effort when its own model is clicked', async () => {
    savePinnedModels([{ id: 'openai::luna', effort: 'low', harness: 'iii' }])
    await open()
    await click('[data-model-option="openai::luna"]')
    expect(onChange).toHaveBeenCalledWith('openai::luna', 'high')
    expect(onThinkingLevelChange).not.toHaveBeenCalled()
  })

  it('a favorite remembers the effort it is used at', async () => {
    savePinnedModels([{ id: 'openai::luna', effort: 'high', harness: 'iii' }])
    await open()
    await click('[data-effort-level="low"]')
    expect(onThinkingLevelChange).toHaveBeenCalledWith('low')
    expect(loadPinnedModels()[0].effort).toBe('low')
  })
})

describe('keys', () => {
  it('goes left to the harnesses, right to the effort, and back', async () => {
    await open()
    act(() => search().focus())
    await press('ArrowLeft')
    expect(document.activeElement?.getAttribute('data-rail-tab')).toBe('iii')
    await press('ArrowDown')
    expect(document.activeElement?.getAttribute('data-rail-tab')).toBe('codex')
    expect(rows()).toContain('list/codex/agent::astra')
    await press('ArrowUp')
    await press('ArrowRight')
    expect(document.activeElement).toBe(search())
    await press('ArrowRight')
    expect(document.activeElement?.getAttribute('data-effort-level')).toBe(
      'high',
    )
    await press('ArrowUp')
    expect(onThinkingLevelChange).toHaveBeenCalledWith('low')
    await press('ArrowLeft')
    expect(document.activeElement).toBe(search())
  })

  it('searches what is typed on a button, and walks from there too', async () => {
    await open()
    act(() => get('[data-model-star]').focus())
    await press('a')
    expect(document.activeElement).toBe(search())
    act(() => get('[data-model-star]').focus())
    await press('ArrowDown')
    expect(document.activeElement).toBe(search())
    await press('Enter')
    expect(onChange).toHaveBeenCalledWith('openai::plain', 'default')
    await press('End')
    expect(search().getAttribute('aria-activedescendant')).toBe(
      'model-option-older',
    )
  })

  it('picks a row by its number, and leaves the caret alone in typed text', async () => {
    await open()
    act(() => search().focus())
    await press('2', { metaKey: true })
    expect(onChange).toHaveBeenCalledWith('openai::plain', 'default')
    await type('lun')
    search().setSelectionRange(1, 1)
    await press('ArrowLeft')
    expect(document.activeElement).toBe(search())
  })

  it('finds a harness by name and a model with a typo, and Enter takes it', async () => {
    await open()
    await type('codex')
    expect(rows()).toEqual([
      'search/codex/agent::astra',
      'search/codex/agent::comet',
    ])
    await type('asrta')
    expect(rows()).toEqual(['search/codex/agent::astra'])
    act(() => search().focus())
    await press('Enter')
    expect(onPick).toHaveBeenCalledWith(
      expect.objectContaining({ id: 'codex' }),
      'agent::astra',
      'default',
    )
  })
})

describe('what is folded and what is locked', () => {
  it('folds older models away until they are asked for', async () => {
    await open()
    expect(rows().at(-1)).toBe('older')
    await click('[data-model-row="older"]')
    expect(rows().at(-1)).toBe('list/iii/openai::relic')
  })

  it('shows the models of a locked chat, says why, and changes nothing', async () => {
    await open({ lockedReason: 'The agent profile “Gardener” sets the model.' })
    expect(get('[data-model-locked]').textContent).toContain('Gardener')
    await click('[data-model-option="openai::plain"]')
    await click('[data-effort-level="low"]')
    expect(onChange).not.toHaveBeenCalled()
    expect(onThinkingLevelChange).not.toHaveBeenCalled()
  })
})
