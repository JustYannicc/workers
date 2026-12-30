// @vitest-environment jsdom

import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, type ComponentProps, useState } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { WorkspacePanes } from '@/App'
import {
  type UseWorkspaceTabsReturn,
  useWorkspaceTabs,
} from '@/hooks/use-workspace-tabs'
import {
  DEFAULT_APPEARANCE,
  readAppearance,
  writeAppearance,
} from '@/lib/appearance-prefs'
import { isSharedScreen } from '@/lib/chat-panels'
import {
  resetChatsOnScreenForTest,
  setPaneChatShown,
} from '@/lib/chats-on-screen'
import { subscribePanelOpen } from '@/lib/panel-context'
import {
  fetchWorkspaceLayout,
  setWorkspaceLayout,
  type WorkspaceLayoutValue,
} from '@/lib/workspace-layout'

type Divider = ComponentProps<
  typeof import('@/components/workspace/pane-controls').ResizeHandle
>
const { dividers } = vi.hoisted(() => ({ dividers: [] as Divider[] }))

vi.mock('@/lib/workspace-layout', async (original) => ({
  ...(await original<typeof import('@/lib/workspace-layout')>()),
  fetchWorkspaceLayout: vi.fn(),
  setWorkspaceLayout: vi.fn(),
}))
vi.mock('@/lib/conversations-context', () => ({
  useConversationsCtx: () => ({ conversations: [] }),
}))
const chatPane = vi.hoisted(() => ({
  actions: undefined as import('@/lib/pane-actions').PaneActions | undefined,
}))
vi.mock('@/components/chat/ChatPanel', async () => {
  const { usePaneActions } = await import('@/lib/pane-actions')
  return {
    ChatPanel: () => {
      chatPane.actions = usePaneActions()
      return null
    },
  }
})
vi.mock('@/components/chat/decision/DecisionSideChat', () => ({}))
vi.mock('@/components/PaletteHost', () => ({}))
vi.mock('@/components/workspace/WorkspaceHeader', () => ({}))
vi.mock('@/components/workspace/pane-controls', async (original) => ({
  ...(await original<typeof import('@/components/workspace/pane-controls')>()),
  ResizeHandle: (props: Divider) => {
    dividers.push(props)
    return null
  },
  EdgeAddZone: () => null,
}))
vi.mock('@/pages/Configuration', () => ({}))
vi.mock('@/pages/Ext', () => ({ ExtPage: () => null }))
vi.mock('@/pages/Workers', () => ({ Workers: () => null }))
vi.mock('@/pages/TracesV2', () => ({ TracesV2: () => null }))

const commandsRef: ComponentProps<typeof WorkspacePanes>['commandsRef'] = {
  current: null,
}
let workspace: UseWorkspaceTabsReturn
let mobilePanel: number
let server: WorkspaceLayoutValue
let root: Root
let host: HTMLDivElement

function Panes() {
  workspace = useWorkspaceTabs({ isSharedScreen })
  const [index, setIndex] = useState(0)
  mobilePanel = index
  return (
    <WorkspacePanes
      workspace={workspace}
      commandsRef={commandsRef}
      mobilePanelIndex={index}
      onMobilePanelIndexChange={setIndex}
      onPaneInteraction={vi.fn()}
      onRequestClosePanes={(_tab, _ids, close) => close()}
      onRequestClosePaneTab={(_tab, _id, close) => close()}
    />
  )
}

/** Show the workspace on a phone or a desktop, without motion. */
async function render(phone: boolean) {
  vi.stubGlobal('matchMedia', (query: string) =>
    Object.assign(new EventTarget(), {
      matches: query.includes('reduced-motion')
        ? true
        : query === '(width < 40rem)'
          ? phone
          : !phone,
    }),
  )
  await act(async () =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <Panes />
      </QueryClientProvider>,
    ),
  )
  await vi.waitFor(() => expect(workspace.layoutSource).toBe('server'))
}

const scrollTo = HTMLElement.prototype.scrollTo

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  HTMLElement.prototype.scrollTo = vi.fn()
  localStorage.clear()
  sessionStorage.clear()
  vi.spyOn(document, 'hasFocus').mockReturnValue(true)
  resetChatsOnScreenForTest()
  dividers.length = 0
  server = {
    tabs: [
      { id: 'home', columns: 1, screens: ['chat'], paneIds: ['pane-chat'] },
      { id: 'other', columns: 1, screens: ['chat:c'], paneIds: ['pane-c'] },
    ],
    activeTabId: 'home',
  }
  setPaneChatShown('home:pane-chat', 'a')
  vi.mocked(fetchWorkspaceLayout).mockImplementation(async () =>
    structuredClone(server),
  )
  vi.mocked(setWorkspaceLayout).mockImplementation(async (value) => {
    server = structuredClone(value)
  })
  // In the document, so that the focus can move.
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})

afterEach(async () => {
  await act(async () => {
    root.unmount()
    writeAppearance(DEFAULT_APPEARANCE)
  })
  document.body.replaceChildren()
  HTMLElement.prototype.scrollTo = scrollTo
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('a phone shows what was opened, a chat too', async () => {
  await render(true)
  // A chat more on screen is another arrangement, not a reason to go back.
  await act(async () => commandsRef.current?.openScreen('chat:x'))
  await vi.waitFor(() => {
    expect(workspace.activeTab.screens).toEqual(['chat', 'chat:x'])
    expect(mobilePanel).toBe(1)
  })
  await act(async () => commandsRef.current?.openScreen('ext:ide'))
  await vi.waitFor(() => {
    expect(workspace.activeTab.screens[mobilePanel]).toBe('ext:ide')
  })
})

it('a page opened for a chat off screen does not hold up the next one', async () => {
  await render(false)
  // The second open waits for the first, and its tab is left meanwhile.
  await act(async () => {
    commandsRef.current?.openScreen('traces')
    commandsRef.current?.openScreen('ext:ide', { forChat: 'b' })
    workspace.activateTab('other')
  })
  await vi.waitFor(() => {
    expect(Object.keys(server.chatPanels as object)).toEqual(['b'])
  })
  await act(async () => commandsRef.current?.openScreen('ext:browser'))
  await vi.waitFor(() => {
    expect(workspace.activeTab.screens).toEqual(['chat:c', 'ext:browser'])
  })
})

it('with one width for every chat a divider stops where it is kept', async () => {
  server.tabs = [
    {
      id: 'home',
      columns: 2,
      screens: ['traces', 'chat'],
      paneIds: ['pane-traces', 'pane-chat'],
      sizes: [0.08, 0.22],
    },
  ]
  server.chatPanels = {
    a: {
      at: 1,
      panels: [{ id: 'ide', screen: 'ext:ide', size: 0.5, side: 'right' }],
    },
  }
  writeAppearance({ sharedPanelWidth: true, panelShare: 0.7 })
  await render(false)
  const expectWidths = (widths: number[]) =>
    expect(workspace.activeTab.sizes).toEqual(
      widths.map((width) => expect.closeTo(width)),
    )
  expectWidths([0.12, 0.18, 0.7])
  // The one between the chat and its panel, drawn last.
  await act(async () => dividers.at(-1)?.onResize(-0.1))
  await act(async () => dividers.at(-1)?.onCommit())
  expectWidths([0.12, 0.12, 0.76])
  expect(readAppearance().panelShare).toBeCloseTo(0.76)

  // The drag is over: a width from elsewhere is drawn. It leaves half the tab,
  // split between Traces and the chat as they are stored.
  await act(async () => void writeAppearance({ panelShare: 0.5 }))
  expect(dividers.at(-1)?.value).toBeCloseTo(50 * (0.22 / 0.3))
})

it("a chat's button opens its page beside it, closes it, and gives the keyboard back", async () => {
  await render(false)
  // What the app does with a page somebody opened.
  const off = subscribePanelOpen(({ pageId, conversationId }) =>
    commandsRef.current?.openScreen(`ext:${pageId}`, {
      forChat: conversationId ?? undefined,
    }),
  )
  await act(async () => workspace.activateTab('home'))
  const panels = () => (server.chatPanels ?? {}) as Record<string, unknown>
  await act(async () => chatPane.actions?.togglePage('ext:ide'))
  await vi.waitFor(() => {
    expect(workspace.activeTab.screens).toEqual(['chat', 'ext:ide'])
    expect(Object.keys(panels())).toEqual(['a'])
    expect(chatPane.actions?.openScreens).toContain('ext:ide')
  })

  // A column further right is not where the keyboard goes.
  await act(async () =>
    commandsRef.current?.split('right', {
      paneId: workspace.activeTab.paneIds?.at(-1) ?? '',
      screen: 'traces',
    }),
  )
  await vi.waitFor(() => {
    expect(workspace.activeTab.screens).toHaveLength(3)
  })
  const panel = (column: number) =>
    document.querySelector<HTMLElement>(`[data-workspace-panel="${column}"]`)
  const at = workspace.activeTab.screens.indexOf('ext:ide')
  panel(at)?.focus()
  expect(document.activeElement).toBe(panel(at))
  await act(async () => chatPane.actions?.togglePage('ext:ide'))
  await vi.waitFor(() => {
    expect(workspace.activeTab.screens).not.toContain('ext:ide')
    expect(document.activeElement).toBe(
      panel(workspace.activeTab.screens.indexOf('chat')),
    )
    expect(panels()).toEqual({})
  })
  off()
})

it('a page closed from inside its pane tab gives the keyboard back to the chat', async () => {
  await render(false)
  await act(async () => workspace.activateTab('home'))
  await act(async () =>
    commandsRef.current?.openScreen('ext:browser', { forChat: 'a' }),
  )
  await vi.waitFor(() => {
    expect(workspace.activeTab.screens).toContain('ext:browser')
  })
  await act(async () =>
    commandsRef.current?.openScreen('ext:ide', { forChat: 'a' }),
  )
  await vi.waitFor(() => {
    expect(document.querySelectorAll('[role="tab"]')).toHaveLength(2)
  })
  const shown = document
    .querySelector('[data-workspace-panel="1"]')
    ?.querySelector('[data-pane-tab-shown]')
  const inside = shown?.appendChild(document.createElement('button'))
  inside?.focus()
  expect(document.activeElement).toBe(inside)
  await act(async () => chatPane.actions?.togglePage('ext:ide'))
  await vi.waitFor(() => {
    expect(workspace.activeTab.screens).toEqual(['chat', 'ext:browser'])
    expect(document.activeElement).toBe(
      document.querySelector('[data-workspace-panel="0"]'),
    )
  })
})

async function split({ phone = false, several = false } = {}) {
  server.tabs = [
    {
      id: 'home',
      screens: ['chat', 'traces', 'workers'],
      paneIds: ['pane-chat', 'logs', 'tools'],
      paneTabs: several
        ? {
            tools: [
              { id: 'tools', screen: 'workers' },
              { id: 'editor', screen: 'ext:ide' },
            ],
          }
        : undefined,
    },
  ]
  await render(phone)
  for (const id of ['pane-chat', 'logs', 'tools']) {
    vi.spyOn(pane(id), 'getBoundingClientRect').mockReturnValue(
      new DOMRect(0, 0, 400, 600),
    )
  }
}

function element(selector: string) {
  const el = host.querySelector<HTMLElement>(selector)
  if (!el) throw new Error(`Missing ${selector}`)
  return el
}
const pane = (id: string) => element(`[data-workspace-pane-id="${id}"]`)
const grip = (id: string) =>
  element(`[data-workspace-pane-id="${id}"] [aria-label^="reorder panel"]`)
const tab = (id: string) => element(`[role="tab"][data-pane-tab-id="${id}"]`)

async function drag(el: HTMLElement, type: string, clientX = 200) {
  const event = Object.assign(
    new MouseEvent(type, { bubbles: true, cancelable: true, clientX }),
    {
      dataTransfer: { setData: vi.fn(), setDragImage: vi.fn() },
    },
  )
  await act(async () => {
    el.dispatchEvent(event)
  })
  return event.defaultPrevented
}

it('uses the grip of a lone tab to join another pane, without extra strips', async () => {
  await split()
  expect(host.querySelector('[data-pane-tab-strip]')).toBeNull()
  const original = workspace.activeTab
  await drag(grip('logs'), 'dragstart')
  expect(await drag(pane('tools'), 'dragover')).toBe(true)
  expect(pane('tools').querySelector('[data-tab-drop="into"]')).toBeTruthy()
  expect(workspace.activeTab).toEqual(original)
  const pressEscape = async () => {
    const event = new KeyboardEvent('keydown', {
      key: 'Escape',
      bubbles: true,
      cancelable: true,
    })
    await act(async () => {
      document.dispatchEvent(event)
    })
    return event.defaultPrevented
  }
  // Only the Escape that ends a drag is claimed, leaving Stop alone.
  expect(await pressEscape()).toBe(true)
  expect(await pressEscape()).toBe(false)
  expect(host.querySelector('[data-tab-drop]')).toBeNull()
  await drag(pane('tools'), 'drop')
  await drag(grip('logs'), 'dragstart')
  await drag(pane('tools'), 'dragover')
  await drag(document.body, 'drop')
  expect(host.querySelector('[data-tab-drop]')).toBeNull()
  expect(workspace.activeTab).toEqual(original)
  await drag(grip('logs'), 'dragstart')
  await drag(pane('tools'), 'dragover')
  await drag(pane('tools'), 'drop')
  expect(workspace.activeTab.screens).toEqual(['chat', 'traces'])
  expect(workspace.activeTab.paneTabs?.tools.map((t) => t.id)).toEqual([
    'tools',
    'logs',
  ])
  await drag(tab('logs'), 'dragstart')
  expect(await drag(pane('pane-chat'), 'dragover')).toBe(false)
  expect(host.querySelector('[data-tab-drop]')).toBeNull()
  await drag(pane('tools'), 'dragover', 390)
  expect(pane('tools').querySelector('[data-tab-drop="right"]')).toBeTruthy()
  await drag(pane('tools'), 'drop', 390)
  expect(workspace.activeTab.screens).toEqual(['chat', 'workers', 'traces'])
})

it('drops the grip of a lone tab to the far side of another pane', async () => {
  await split()
  await drag(grip('logs'), 'dragstart')
  await drag(pane('tools'), 'dragover', 390)
  expect(pane('tools').querySelector('[data-tab-drop="right"]')).toBeTruthy()
  await drag(pane('tools'), 'drop', 390)
  expect(workspace.activeTab.paneIds).toEqual(['pane-chat', 'tools', 'logs'])
  expect(host.querySelector('[data-pane-tab-strip]')).toBeNull()
})

it('reorders a chat by its grip when the middle cannot take it', async () => {
  await split()
  await drag(grip('pane-chat'), 'dragstart')
  await drag(pane('logs'), 'dragover')
  expect(pane('logs').dataset.panelDragState).toBe('target')
  expect(host.querySelector('[data-tab-drop]')).toBeNull()
  await drag(pane('logs'), 'drop')
  expect(workspace.activeTab.paneIds).toEqual(['logs', 'pane-chat', 'tools'])
})

it('falls back to reordering when the destination has the same page', async () => {
  server.tabs = [
    {
      id: 'home',
      screens: ['workers', 'workers'],
      paneIds: ['first', 'second'],
    },
  ]
  await render(false)
  vi.spyOn(pane('second'), 'getBoundingClientRect').mockReturnValue(
    new DOMRect(0, 0, 400, 600),
  )
  await drag(grip('first'), 'dragstart')
  await drag(pane('second'), 'dragover')
  expect(pane('second').dataset.panelDragState).toBe('target')
  await drag(pane('second'), 'drop')
  expect(workspace.activeTab.paneIds).toEqual(['second', 'first'])
})

it('moves a pane with several tabs intact by its grip', async () => {
  await split({ several: true })
  await drag(grip('tools'), 'dragstart')
  await drag(pane('logs'), 'dragover')
  expect(pane('logs').dataset.panelDragState).toBe('target')
  await drag(pane('logs'), 'drop')
  expect(workspace.activeTab.paneIds).toEqual(['pane-chat', 'tools', 'logs'])
  expect(workspace.activeTab.paneTabs?.tools.map((t) => t.id)).toEqual([
    'tools',
    'editor',
  ])
})

it('marks the strip gap without moving tabs until the drop', async () => {
  await split({ several: true })
  vi.spyOn(tab('tools'), 'getBoundingClientRect').mockReturnValue(
    new DOMRect(0, 0, 120, 36),
  )
  await drag(grip('logs'), 'dragstart')
  await drag(tab('tools'), 'dragover', 10)
  expect(tab('tools').querySelector('[data-tab-insertion]')).toBeTruthy()
  expect(host.querySelector('[data-tab-drop]')).toBeNull()
  expect(workspace.activeTab.screens).toEqual(['chat', 'traces', 'workers'])
  await drag(tab('tools'), 'drop', 10)
  expect(workspace.activeTab.paneTabs?.tools.map((t) => t.id)).toEqual([
    'logs',
    'tools',
    'editor',
  ])
  const order = ['logs', 'tools', 'editor']
  for (const [index, id] of order.entries()) {
    vi.spyOn(tab(id), 'getBoundingClientRect').mockReturnValue(
      new DOMRect(120 * index, 0, 120, 36),
    )
  }
  await drag(tab('logs'), 'dragstart')
  await drag(tab('tools'), 'dragover', 230)
  expect(tab('editor').querySelector('[data-tab-insertion]')).toBeTruthy()
  await drag(tab('tools'), 'drop', 230)
  expect(workspace.activeTab.paneTabs?.tools.map((t) => t.id)).toEqual([
    'tools',
    'logs',
    'editor',
  ])
})

it('offers only possible moves from the keyboard and follows a moved tab on touch', async () => {
  await split({ phone: true, several: true })
  expect(tab('tools').draggable).toBe(false)
  await act(async () => {
    tab('tools').dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'F10',
        shiftKey: true,
        bubbles: true,
      }),
    )
  })
  const items = () => [
    ...document.querySelectorAll<HTMLElement>('[role="menuitem"]'),
  ]
  const expectMenu = (labels: string[]) =>
    vi.waitFor(() =>
      expect(items().map((el) => el.textContent)).toEqual(labels),
    )
  await expectMenu([
    'Move right',
    'Move to the pane on the left',
    'Move to a new pane on the right',
    'Move to a new pane below',
  ])
  await act(async () => items()[1].click())
  await vi.waitFor(() => {
    expect(workspace.activeTab.screens).toEqual(['chat', 'workers', 'ext:ide'])
    expect(mobilePanel).toBe(1)
  })
  await act(async () =>
    tab('tools').querySelector<HTMLButtonElement>('[data-tab-menu]')?.click(),
  )
  await expectMenu([
    'Move left',
    'Move to the pane on the right',
    'Move to a new pane on the right',
    'Move to a new pane below',
  ])
  await act(async () => items()[2].click())
  await vi.waitFor(() => {
    expect(workspace.activeTab.screens).toEqual([
      'chat',
      'traces',
      'workers',
      'ext:ide',
    ])
    expect(mobilePanel).toBe(2)
  })
})
