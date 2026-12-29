// @vitest-environment jsdom
import { errorCode } from '@iii-dev/console-ui/format'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { SerializedConfigWriter } from '@/hooks/lib/serialized-config-writer'
import { loadPaneChat, savePaneChat } from '@/lib/chat-pane-selection'
import { parseChatPanels } from '@/lib/chat-panels'
import { withNewEvents } from '@/lib/panel-events'
import { WindowLayout } from '@/lib/window-layout'
import type { WorkspaceLayoutValue } from '@/lib/workspace-layout'
import {
  defaultTabs,
  parseWorkspaceTabs,
  tabPaneIds,
  type WorkspaceTab,
} from '@/lib/workspace-tabs'

function memoryStorage(from: Record<string, string> = {}) {
  const values = new Map(Object.entries(from))
  return {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => void values.set(key, value),
    removeItem: (key: string) => void values.delete(key),
    copy: () => memoryStorage(Object.fromEntries(values)),
  }
}
type Session = ReturnType<typeof memoryStorage>
type Update = (value: WorkspaceLayoutValue) => WorkspaceLayoutValue

/** The ADE worker's one stored layout, with sorted keys as it stores them. */
let stored: WorkspaceLayoutValue | null = null
let reads = 0
let away = false
let focused = true
/** Runs once between a window's read and its write. */
let between: (() => void) | null = null

function sorted(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(sorted)
  if (!value || typeof value !== 'object') return value
  return Object.fromEntries(
    Object.keys(value)
      .sort()
      .map((key) => [key, sorted((value as WorkspaceLayoutValue)[key])]),
  )
}
const store = (value: WorkspaceLayoutValue) => {
  const revision = Number(stored?.revision ?? 0) + 1
  stored = sorted({ ...value, revision }) as WorkspaceLayoutValue
}

/** One browser tab. Only one of them runs at a time here. */
class Window {
  layout: WindowLayout
  private readonly writer: SerializedConfigWriter
  constructor(readonly session: Session = memoryStorage()) {
    this.enter()
    this.layout = new WindowLayout({
      readStored: async () => {
        reads += 1
        if (away) throw new Error('no engine')
        return structuredClone(stored)
      },
      writeStored: async (value, base) => {
        between?.()
        between = null
        if (away) throw new Error('no engine')
        if ((base.revision ?? 0) !== (stored?.revision ?? 0))
          throw Object.assign(new Error('moved'), {
            code: 'WORKSPACE_CONFLICT',
          })
        store(structuredClone(value))
      },
    })
    this.writer = new SerializedConfigWriter({
      readRemote: () => this.layout.read(),
      readForWrite: () => this.layout.readForWrite(),
      writeRemote: (value, base) => this.layout.write(value, base),
      readCached: () => this.layout.initial(),
      publish: (value) => this.layout.keep(value),
      retryOn: (error) => errorCode(error) === 'WORKSPACE_CONFLICT',
    })
  }
  enter() {
    vi.stubGlobal('sessionStorage', this.session)
  }
  /** A change made here; without one, the window is just being used. */
  async use(update: Update = (value) => value) {
    this.enter()
    if (!this.layout.initial()) await this.look()
    this.layout.keep(this.writer.enqueue(update))
    await this.writer.whenIdle()
  }
  /** What the ring makes the window read, and the confirmation after it. */
  async look(): Promise<WorkspaceLayoutValue> {
    this.enter()
    this.layout.keep((await this.layout.read()) ?? {})
    if (this.layout.needsConfirming()) await this.use()
    return this.layout.initial() ?? {}
  }
  close() {
    this.enter()
    this.layout.mark(true)
  }
  reload(): Window {
    this.close()
    return new Window(this.session)
  }
}

const tab = (id: string, screens: string[]) => ({
  id,
  columns: screens.length,
  screens,
  paneIds: screens.map((_, index) => `${id}-pane-${index}`),
})
const screens = (value: WorkspaceLayoutValue) =>
  parseWorkspaceTabs(value).map((entry) => entry.screens)
const ids = (value: WorkspaceLayoutValue) =>
  parseWorkspaceTabs(value).flatMap((entry) => [entry.id, ...tabPaneIds(entry)])
const shared = (a: Window, b: Window) => {
  const mine = ids(a.layout.initial() ?? {})
  return ids(b.layout.initial() ?? {}).filter((id) => mine.includes(id))
}
const withTab =
  (id: string, list: string[]): Update =>
  (value) => ({
    ...value,
    tabs: [...parseWorkspaceTabs(value), tab(id, list)],
    activeTabId: id,
    activatedAt: 1,
    activatedBy: 'browser',
  })

/** `ade::workspace::open` in a new tab. */
const agentOpens = (id: string, list: string[], at: number) =>
  store({
    ...withTab(id, list)(stored ?? {}),
    activatedAt: at,
    activatedBy: 'function',
  })
/** `open` or `close` in the tab that is there; `at` when it activates. */
const agentEdits = (id: string, list: string[], at?: number) =>
  store({
    ...stored,
    tabs: parseWorkspaceTabs(stored ?? {}).map((entry) =>
      entry.id === id ? { ...entry, ...tab(id, list) } : entry,
    ),
    ...(at && { activeTabId: id, activatedAt: at, activatedBy: 'function' }),
  })

const HOME = ['chat', 'traces']

beforeEach(() => {
  vi.stubGlobal('localStorage', memoryStorage())
  stored = null
  store({ tabs: [tab('home', HOME)], activeTabId: 'home' })
  reads = 0
  away = false
  focused = true
  between = null
  vi.spyOn(document, 'hasFocus').mockImplementation(() => focused)
})
afterEach(() => vi.unstubAllGlobals())

describe('a window has its own layout', () => {
  it('changes in one never reach another, which asks nothing', async () => {
    const a = new Window()
    await a.use()
    const b = new Window()
    const before = await b.look()
    await a.use(withTab('second', ['workers']))
    reads = 0
    expect(await b.look()).toEqual(before)
    expect(reads).toBe(0)
    expect(screens(await a.look())).toEqual([HOME, ['workers']])
  })

  it('is there after a reload without asking the ADE worker, ids included', async () => {
    const a = new Window()
    await a.use(withTab('second', ['workers']))
    const before = a.layout.initial()
    reads = 0
    const again = a.reload()
    expect(again.layout.initial()).toEqual(before)
    expect(again.layout.windowId).toBe(a.layout.windowId)
    expect(reads).toBe(0)
  })

  it('starts as a copy with its own ids while the window it copies is open', async () => {
    const a = new Window()
    await a.use(withTab('second', ['chat', 'ext:ide']))
    savePaneChat('second:second-pane-0', 'chat-7')
    const b = new Window()
    const copy = b.layout.initial() ?? {}
    expect(screens(copy)).toEqual([HOME, ['chat', 'ext:ide']])
    expect(shared(a, b)).toEqual([])
    expect(b.layout.windowId).not.toBe(a.layout.windowId)
    // The same tab is in front, and its chat column shows the same chat.
    const second = parseWorkspaceTabs(copy)[1]
    expect(copy.activeTabId).toBe(second.id)
    expect(loadPaneChat(`${second.id}:${tabPaneIds(second)[0]}`)).toBe('chat-7')
  })

  it('copies the tabs behind a pane that never had an id of its own', async () => {
    const behind = [
      { id: 'one', screen: 'traces' },
      { id: 'two', screen: 'ext:ide' },
    ]
    store({
      tabs: [
        {
          id: 'home',
          columns: 2,
          screens: HOME,
          paneTabs: { 'home:pane:1': behind },
        },
      ],
    })
    await new Window().use()
    const copy = parseWorkspaceTabs(new Window().layout.initial() ?? {})[0]
    const kept = (copy as WorkspaceTab).paneTabs?.[tabPaneIds(copy)[1]]
    expect(kept?.map((entry) => entry.screen)).toEqual(['traces', 'ext:ide'])
  })

  it('hands the ids of a closed window to one new window only', async () => {
    const a = new Window()
    await a.use()
    const before = ids(a.layout.initial() ?? {})
    a.close()
    const b = new Window()
    expect(ids(b.layout.initial() ?? {})).toEqual(before)
    const c = new Window()
    await c.use()
    // Closed, taken over by b, and opened again while c was used last.
    const reopened = new Window(a.session)
    expect(shared(b, reopened)).toEqual([])
    expect(shared(c, reopened)).toEqual([])
    // A plain reload keeps them, whoever was used last.
    expect(ids(b.reload().layout.initial() ?? {})).toEqual(before)
  })

  it('gives a duplicated tab its own ids and the same tab in front', async () => {
    const a = new Window()
    await a.use(withTab('second', ['workers']))
    a.session.setItem(
      'iii-workspace-active',
      JSON.stringify({ tabId: 'second', at: 1 }),
    )
    const twin = new Window(a.session.copy())
    expect(shared(a, twin)).toEqual([])
    expect(twin.layout.windowId).not.toBe(a.layout.windowId)
    expect(
      JSON.parse(twin.session.getItem('iii-workspace-active') ?? '').tabId,
    ).toBe(parseWorkspaceTabs(twin.layout.initial() ?? {})[1].id)
  })

  it('two windows that both start before either was used share no ids', async () => {
    stored = {}
    const a = new Window()
    const b = new Window()
    await Promise.all([a.look(), b.look()])
    expect(screens(b.layout.initial() ?? {})).toEqual(
      defaultTabs().map((entry) => entry.screens),
    )
    expect(shared(a, b)).toEqual([])
  })
})

describe('what a function opens or closes', () => {
  it('is shown once in a window that is reloaded or copied before it is used', async () => {
    const a = new Window()
    await a.use()
    a.close()
    agentOpens('agent', ['ext:browser'], 900)
    vi.stubGlobal('localStorage', memoryStorage())
    const b = new Window()
    await b.look()
    const c = new Window()
    await b.reload().use()
    expect(screens(stored ?? {})).toEqual([HOME, ['ext:browser']])
    await c.use()
    expect(screens(await c.look())).toEqual([HOME, ['ext:browser']])
  })

  it('adds one column to a tab that was changed here meanwhile', async () => {
    const a = new Window()
    await a.use()
    away = true
    await a.use((value) => ({
      ...value,
      tabs: parseWorkspaceTabs(value).map((entry) => ({
        ...entry,
        name: 'Mine',
      })),
    }))
    away = false
    agentEdits('home', [...HOME, 'ext:ide'], 900)
    await a.use()
    const shown = parseWorkspaceTabs(await a.look())
    expect(shown).toHaveLength(1)
    expect(shown[0]).toMatchObject({
      name: 'Mine',
      screens: [...HOME, 'ext:ide'],
    })
  })

  it('is shown when the stored layout was reset and no window wrote it yet', async () => {
    const a = new Window()
    await a.use()
    stored = null
    store({ tabs: [tab('home', HOME)], activeTabId: 'home' })
    agentOpens('agent', ['ext:browser'], 900)
    await a.use()
    expect(screens(await a.look())).toEqual([HOME, ['ext:browser']])
  })

  it.each(['before', 'during'])(
    'is shown when nothing was stored and it came %s the first write',
    async (when) => {
      stored = {}
      const window = new Window()
      await window.look()
      // The ADE worker starts from the default tab, as the window does.
      const [home] = defaultTabs()
      const opens = () => {
        store({ tabs: [home], activeTabId: home.id })
        agentEdits(home.id, ['chat', 'ext:ide'], 5)
      }
      if (when === 'during') between = opens
      else opens()
      await window.use()

      expect(screens(await window.look())).toEqual([['chat', 'ext:ide']])
      expect(screens(stored ?? {})).toEqual([['chat', 'ext:ide']])
    },
  )

  it('goes on reaching the window in use when another one writes late', async () => {
    const a = new Window()
    await a.use()
    const b = new Window()
    await b.use()
    focused = false
    await a.use(withTab('late', ['workers']))
    expect(screens(await a.look())).toEqual([HOME, ['workers']])
    expect(stored?.windowId).toBe(b.layout.windowId)
    agentOpens('agent', ['ext:browser'], 900)
    expect(screens(await b.look())).toEqual([HOME, ['ext:browser']])
  })

  it('lands in the window used last and in no other', async () => {
    const a = new Window()
    await a.use()
    const b = new Window()
    await b.use()
    await a.look()
    agentOpens('agent', ['chat', 'ext:browser'], 900)
    expect(screens(await a.look())).toEqual([HOME])
    expect(screens(await b.look())).toEqual([HOME, ['chat', 'ext:browser']])
    // Using the other one now does not bring it there as well.
    await a.use()
    expect(screens(await a.look())).toEqual([HOME])
  })

  it('waits for the next window used, all of it, and is shown once', async () => {
    const a = new Window()
    await a.use()
    const b = new Window()
    a.close()
    agentOpens('one', ['ext:ide'], 900)
    agentOpens('two', ['ext:browser'], 901)
    await b.use()
    const shown = await b.look()
    expect(screens(shown)).toEqual([HOME, ['ext:ide'], ['ext:browser']])
    expect(shown.activeTabId).toBe(parseWorkspaceTabs(shown)[2].id)
    expect(shown).toMatchObject({ activatedAt: 901, activatedBy: 'function' })
    const c = new Window(memoryStorage())
    await c.use()
    expect(screens(await c.look())).toHaveLength(3)
  })

  it('is shown once on a device that had no layout yet', async () => {
    const a = new Window()
    await a.use()
    a.close()
    agentOpens('agent', ['ext:browser'], 900)
    vi.stubGlobal('localStorage', memoryStorage())
    const b = new Window()
    await b.use()
    expect(screens(await b.look())).toEqual([HOME, ['ext:browser']])
  })

  it('reaches a window that was reloaded and not touched since', async () => {
    const a = new Window()
    await a.use(withTab('second', ['chat', 'ext:ide']))
    const again = a.reload()
    agentOpens('agent', ['ext:browser'], 900)
    agentEdits('home', ['chat'])
    expect(screens(await again.look())).toEqual([
      ['chat'],
      ['chat', 'ext:ide'],
      ['ext:browser'],
    ])
  })

  it('stays when it lands between a change here and its write', async () => {
    const a = new Window()
    await a.use()
    between = () => agentEdits('home', ['chat'])
    await a.use(withTab('mine', ['workers']))
    expect(screens(await a.look())).toEqual([['chat'], ['workers']])
    between = () => agentOpens('agent', ['ext:browser'], 900)
    await a.use(withTab('more', ['workers']))
    expect(screens(await a.look())).toEqual([
      ['chat'],
      ['workers'],
      ['ext:browser'],
      ['workers'],
    ])
  })

  it('a second open is not lost while the first is being confirmed', async () => {
    const a = new Window()
    await a.use()
    agentOpens('one', ['ext:ide'], 900)
    between = () => agentOpens('two', ['ext:browser'], 901)
    const shown = await a.look()
    expect(screens(shown)).toEqual([HOME, ['ext:ide'], ['ext:browser']])
    expect(shown).toMatchObject({ activeTabId: 'two', activatedAt: 901 })
  })

  it('does not come back once it was closed here, though nobody could be told', async () => {
    const a = new Window()
    await a.use()
    agentOpens('agent', ['ext:browser'], 900)
    a.enter()
    a.layout.keep((await a.layout.read()) ?? {})
    away = true
    await a.use((value) => ({
      ...value,
      tabs: parseWorkspaceTabs(value).filter((entry) => entry.id !== 'agent'),
    }))
    away = false
    await a.use()
    expect(screens(await a.look())).toEqual([HOME])
    expect(screens(stored ?? {})).toEqual([HOME])
  })
})

describe('a panel a function opens for a chat', () => {
  /** A call for a chat, as the ADE worker stores and notes it. */
  const agent = (screen: string, side?: 'left' | 'right') => {
    const list = (stored?.panelEvents ?? { id: 'list-1', events: [] }) as {
      id: string
      events: { seq: number }[]
    }
    const seq = (list.events.at(-1)?.seq ?? 0) + 1
    const event = { seq, chatId: 'chat-1', screen, side }
    const only = { id: 'now', events: [event] }
    store({
      ...withNewEvents(stored ?? {}, { panelEvents: only }, undefined),
      panelEvents: { ...list, events: [...list.events, event] },
    })
  }
  const opens = (screen: string) => agent(screen, 'right')
  const closes = (screen: string) => agent(screen)
  const panels = (value: WorkspaceLayoutValue) =>
    (parseChatPanels(value)['chat-1']?.panels ?? []).flatMap((panel) =>
      (panel.tabs ?? [panel]).map((entry) => entry.screen),
    )

  it('shows at once in the window used last, and in another when that is used', async () => {
    const a = new Window()
    await a.use()
    const b = new Window()
    await b.use()
    opens('ext:browser')
    expect(panels(await b.look())).toEqual(['ext:browser'])
    expect(panels(await a.look())).toEqual([])
    await a.use()
    expect(panels(await a.look())).toEqual(['ext:browser'])
    // Each has its own pane, and a third one gets it as well.
    const id = (w: Window) =>
      parseChatPanels(w.layout.initial() ?? {})['chat-1'].panels[0].id
    expect(id(a)).not.toBe(id(b))
    await b.use()
    expect(panels(await b.look())).toEqual(['ext:browser'])
  })

  it('waits when the window used last is gone', async () => {
    const a = new Window()
    await a.use()
    const b = new Window()
    a.close()
    opens('ext:ide')
    await b.use()
    expect(panels(await b.look())).toEqual(['ext:ide'])
    expect(panels(stored ?? {})).toEqual(['ext:ide'])
  })

  it('stays closed in a window whose person closed it, and elsewhere open', async () => {
    const a = new Window()
    await a.use()
    const b = new Window()
    await b.use()
    opens('ext:browser')
    await b.look()
    await a.use()
    await a.use((value) => ({ ...value, chatPanels: {} }))
    await b.use()
    expect(panels(await b.look())).toEqual(['ext:browser'])
    // Not the one used last when it is loaded again.
    const again = a.reload()
    await again.use()
    expect(panels(await again.look())).toEqual([])
  })

  it('reaches the others also when the one used last has nothing to change', async () => {
    const a = new Window()
    await a.use()
    const b = new Window()
    await b.use((value) => ({
      ...value,
      chatPanels: {
        'chat-1': {
          at: 1,
          panels: [
            { id: 'mine', screen: 'ext:browser', size: 0.3, side: 'left' },
          ],
        },
      },
    }))
    opens('ext:browser')
    await b.look()
    await a.use()
    expect(panels(await a.look())).toEqual(['ext:browser'])
    await a.use((value) => ({ ...value, chatPanels: {} }))
    closes('ext:browser')
    await b.use()
    expect(panels(await b.look())).toEqual([])
  })

  it('counts from the beginning when the stored layout was reset', async () => {
    const a = new Window()
    await a.use()
    for (const _ of [1, 2, 3]) opens('ext:ide')
    await a.look()
    const b = new Window()
    stored = null
    store({ tabs: [tab('home', HOME)], panelEvents: { id: 'new', events: [] } })
    for (const _ of [1, 2, 3]) opens('ext:browser')
    await b.use()
    await a.use()
    expect(panels(await a.look())).toContain('ext:browser')
  })

  it('goes everywhere when the function closes it', async () => {
    const a = new Window()
    await a.use()
    opens('ext:browser')
    opens('ext:ide')
    await a.look()
    const b = new Window()
    await b.use()
    expect(panels(await b.look()).sort()).toEqual(['ext:browser', 'ext:ide'])
    closes('ext:browser')
    await b.look()
    await a.use()
    expect(panels(await a.look())).toEqual(['ext:ide'])
  })

  it('does not bring the panels of a chat to a window as they were moved there by hand', async () => {
    const a = new Window()
    await a.use()
    const b = new Window()
    await b.use((value) => ({
      ...value,
      chatPanels: {
        'chat-1': {
          at: 1,
          panels: [{ id: 'mine', screen: 'ext:ide', size: 0.3, side: 'left' }],
        },
      },
    }))
    await a.use()
    expect(panels(await a.look())).toEqual([])
  })
})

describe('the next window', () => {
  it('starts from the one in use, not from one that only heard of something', async () => {
    const a = new Window()
    await a.use()
    const b = new Window()
    await b.use(withTab('second', ['workers']))
    focused = false
    await a.use((value) => ({ ...value, chatDrafts: {} }))
    focused = true
    expect(screens(new Window().layout.initial() ?? {})).toEqual([
      HOME,
      ['workers'],
    ])
  })
})

describe('when the window used last is closed', () => {
  let now = 0
  beforeEach(() => {
    now = 1_000_000
    vi.spyOn(Date, 'now').mockImplementation(() => now)
  })
  /** Two windows on screen, `b` used last, and nobody clicks any more. */
  const twoOnScreen = async () => {
    const a = new Window()
    await a.use()
    const b = new Window()
    await b.use(withTab('b-tab', ['workers']))
    focused = false
    return [a, b]
  }

  it('one that is on screen takes its place, and gets what an agent opens', async () => {
    const [a, b] = await twoOnScreen()
    now += 60_000
    expect(a.layout.canFollowClosed()).toBe(false)
    b.close()
    now += 3_000
    expect(a.layout.canFollowClosed()).toBe(true)
    await a.use()
    expect(stored?.windowId).toBe(a.layout.windowId)
    agentOpens('agent', ['ext:ide'], 900)
    expect(screens(await a.look())).toEqual([HOME, ['ext:ide']])
  })

  it('the next new window still starts from the closed one', async () => {
    const [a, b] = await twoOnScreen()
    const before = b.layout.initial()
    b.close()
    now += 3_000
    await a.use()
    expect(new Window().layout.initial()).toEqual(before)
  })

  it('once the person uses the one that took its place, that is the template', async () => {
    const [a, b] = await twoOnScreen()
    b.close()
    now += 3_000
    await a.use()
    agentOpens('agent', ['ext:ide'], 900)
    await a.look()
    // A click that changes nothing in the layout.
    focused = true
    a.layout.wasUsed()
    expect(screens(new Window().layout.initial() ?? {})).toEqual([
      HOME,
      ['ext:ide'],
    ])
  })

  it('also when it is closed before the engine answered that it is the one', async () => {
    const [a, b] = await twoOnScreen()
    await a.use()
    focused = true
    between = () => a.layout.mark(true)
    a.enter()
    await a.use()
    focused = false
    expect(stored?.windowId).toBe(a.layout.windowId)
    now += 3_000
    b.enter()
    expect(b.layout.canFollowClosed(a.layout.windowId)).toBe(true)
  })

  it('only one of several takes its place, also when both begin at once', async () => {
    const [a, b] = await twoOnScreen()
    const c = new Window()
    b.close()
    now += 3_000
    // `c` is done between what `a` reads and what it writes.
    const rival = c.layout
    between = () =>
      store({ ...stored, windowId: rival.windowId, written: undefined })
    await a.use()
    expect(stored?.windowId).toBe(rival.windowId)
    expect(a.layout.isNamed()).toBe(false)
    expect(a.layout.canFollowClosed()).toBe(false)
  })

  it('a window that is reloaded keeps its place', async () => {
    const [a, b] = await twoOnScreen()
    b.close()
    now += 1_000
    // Also when something else makes the other one write meanwhile.
    await a.use()
    expect(stored?.windowId).toBe(b.layout.windowId)
    new Window(b.session)
    now += 60_000
    expect(a.layout.canFollowClosed()).toBe(false)
  })

  it('it stays the place of a window on another device', async () => {
    const [a, b] = await twoOnScreen()
    b.close()
    now += 3_000
    store({ ...stored, windowId: 'elsewhere' })
    await a.use()
    expect(stored?.windowId).toBe('elsewhere')
    expect(a.layout.canFollowClosed()).toBe(false)
  })
})

describe('without the ADE worker', () => {
  it('still follows an agent after a write that failed', async () => {
    const a = new Window()
    await a.use()
    between = () => {
      away = true
    }
    await a.use(withTab('mine', ['workers']))
    away = false
    focused = false
    expect(a.layout.needsWrite()).toBe(true)
    agentOpens('agent', ['ext:browser'], 900)
    expect(screens(await a.look())).toEqual([
      HOME,
      ['workers'],
      ['ext:browser'],
    ])
  })

  it('keeps a change made while the engine is away, applies it once, and stores it later', async () => {
    const a = new Window()
    await a.use()
    away = true
    await a.use(withTab('offline', ['workers']))
    expect(screens(await a.look())).toEqual([HOME, ['workers']])
    expect(screens(stored ?? {})).toEqual([HOME])
    away = false
    agentOpens('agent', ['ext:browser'], 900)
    await a.use()
    expect(screens(await a.look())).toEqual([
      HOME,
      ['workers'],
      ['ext:browser'],
    ])
    expect(screens(stored ?? {})).toHaveLength(3)
  })

  it('works on alone when an older one keeps no layout', async () => {
    const a = new Window()
    await a.look()
    stored = null
    await a.use(withTab('second', ['workers']))
    expect(stored).toBeNull()
    expect(a.layout.canBeNamed()).toBe(false)
    expect(a.layout.needsWrite()).toBe(false)
    expect(screens(await a.look())).toEqual([HOME, ['workers']])
  })
})
