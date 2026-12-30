import { expect, it } from 'vitest'
import { SerializedConfigWriter } from '@/hooks/lib/serialized-config-writer'
import { workspaceLayoutTransform } from '@/hooks/use-workspace-tabs'
import * as old from './__fixtures__/flat-layout'
import { withPaneChat } from './chat-panels'
import { inChatView, projectTab } from './chat-panels-view'
import { paneColumns, visualOrder } from './pane-stacks'
import { paneDropEdit, withPaneTabDropped } from './pane-tab-drop'
import { paneTabIds, paneTabsOf, withPaneTabAdded } from './pane-tabs'
import {
  MAX_COLUMNS,
  parseWorkspaceTabs,
  tabPaneIds,
  tabSizes,
  type WorkspaceState,
  type WorkspaceTab,
  withPaneRemoved,
} from './workspace-tabs'

const tab: WorkspaceTab = {
  id: 'w',
  paneIds: ['c', 'p'],
  screens: ['chat', 'traces'],
  sizes: [0.6, 0.4],
  paneTabs: {
    p: [
      { id: 'p', screen: 'traces' },
      { id: 'ide', screen: 'ext:ide' },
      { id: 'web', screen: 'ext:browser' },
    ],
  },
}
const source = { paneId: 'p', tabId: 'ide' }
const below = { paneId: 'p', kind: 'below' } as const
const split = () => withPaneTabDropped(tab, source, below, 'new')

it('halves only the target and allows another row above it', () => {
  const two = split()
  const three = withPaneTabDropped(
    two,
    { paneId: 'p', tabId: 'web' },
    { paneId: 'new', kind: 'above' },
    'third',
  )
  expect(tabSizes(three)).toEqual([0.6, 0.2, 0.1, 0.1])
  expect(paneColumns(three)[1].rows.map((r) => [r.paneId, r.height])).toEqual([
    ['p', 0.5],
    ['third', 0.25],
    ['new', 0.25],
  ])
  expect(paneTabIds(three)).toEqual(['c', 'p', 'web', 'ide'])
  const closed = withPaneRemoved(three, 'third')
  expect(paneColumns(closed)[1].width).toBeCloseTo(0.4)
  expect(withPaneRemoved(closed, 'new').paneStacks).toBeUndefined()
})

it('moves a lone pane, reorders in a stack and joins without losing page identities', () => {
  const stacked = withPaneTabDropped(
    tab,
    { paneId: 'c', tabId: 'c' },
    below,
    'unused',
  )
  expect(visualOrder(stacked)).toEqual([0, 1])
  expect(tabPaneIds(stacked)).toEqual(['p', 'c'])
  const two = split()
  const moved = withPaneTabDropped(
    two,
    { paneId: 'new', tabId: 'ide' },
    { paneId: 'p', kind: 'above' },
    'unused',
  )
  expect(visualOrder(moved)).toEqual([0, 2, 1])
  expect(moved.sizes).toEqual(two.sizes)
  const back = withPaneTabDropped(
    moved,
    { paneId: 'new', tabId: 'ide' },
    { paneId: 'p', kind: 'into' },
    'unused',
  )
  expect(back.paneStacks).toBeUndefined()
  expect(paneTabIds(back)).toEqual(['c', 'p', 'web', 'ide'])
  expect(tabSizes(back)[1]).toBeCloseTo(0.4)
})

it('rejects a missing target, a changed grip, a duplicate frame and overflow', () => {
  expect(
    withPaneTabDropped(tab, source, { kind: 'above', paneId: 'gone' }, 'n'),
  ).toBe(tab)
  expect(withPaneTabDropped(tab, source, below, 'c')).toBe(tab)
  const full = {
    ...tab,
    columns: MAX_COLUMNS,
    paneIds: [
      ...tabPaneIds(tab),
      ...Array.from({ length: MAX_COLUMNS - 2 }, (_, i) => String(i)),
    ],
  }
  expect(withPaneTabDropped(full, source, below, 'n')).toBe(full)
  const two = split()
  const drop = paneDropEdit(two, { paneId: 'new', tabId: 'ide' }, below, 'n')
  const edited = withPaneTabAdded(two, 'new', 'workers', () => 'workers')
  expect(drop(edited)).toBe(edited)
})

it('keeps a hidden chat and its filter through another chat’s edit and a pin', () => {
  const asks = { id: 'filter', traces: { search: 'mine' } }
  const state: WorkspaceState = {
    activeTabId: 'w',
    tabs: [{ id: 'w', paneIds: ['c', 'shared'], screens: ['chat', 'workers'] }],
    chatPanels: {
      a: {
        at: 1,
        panels: [
          {
            id: 'own',
            screen: 'traces',
            size: 0.4,
            side: 'right',
            asks,
            tabs: [
              { id: 'own', screen: 'traces' },
              { id: 'other', screen: 'ext:ide' },
            ],
          },
        ],
      },
    },
  }
  const shown = (chatId: string) => [{ paneId: 'c', chatId }]
  function edit(
    current: WorkspaceState,
    who: string,
    apply: (t: WorkspaceTab) => WorkspaceTab,
  ) {
    return inChatView((s) => ({ ...s, tabs: s.tabs.map(apply) }), {
      shown: { w: shown(who) },
      asking: null,
      isShared: () => true,
    })(current)
  }
  const two = edit(state, 'a', (t) =>
    withPaneTabDropped(
      t,
      { paneId: 'own', tabId: 'own' },
      { paneId: 'shared', kind: 'above' },
      'logs',
    ),
  )
  expect(two.tabs[0].screens).toEqual(['chat', 'workers'])
  expect(two.chatPanels?.a.panels.find((p) => p.id === 'logs')?.asks).toEqual(
    asks,
  )
  const hidden = edit(two, 'b', (t) => ({ ...t, name: 'renamed' }))
  expect(hidden.tabs[0].paneStacks).toEqual(two.tabs[0].paneStacks)
  expect(hidden.chatPanels).toEqual(two.chatPanels)
  const restored = projectTab(
    hidden.tabs[0],
    hidden.chatPanels ?? {},
    shown('a'),
  )
  expect(
    paneColumns(restored).flatMap((c) => c.rows.map((r) => r.paneId)),
  ).toEqual(['c', 'own', 'logs', 'shared'])
  expect(paneTabsOf(restored, 'own')).toEqual([
    { id: 'other', screen: 'ext:ide' },
  ])
  const pinned = edit(hidden, 'a', (t) => withPaneChat(t, 'own', null))
  expect(pinned.tabs[0].screens).toContain('ext:ide')
  expect(pinned.tabs[0].paneStacks).toEqual(two.tabs[0].paneStacks)
})

it('rebases a split on the previous console’s write, keeping its page and the new id', async () => {
  const edit = paneDropEdit(tab, source, below, 'stable')
  let server: Record<string, unknown> = { tabs: [tab], activeTabId: 'w' }
  let writes = 0
  const writer = new SerializedConfigWriter({
    readRemote: async () => server,
    readCached: () => server,
    publish: () => {},
    retryOn: () => true,
    writeRemote: async (value) => {
      if (!writes++) {
        server = old.workspaceLayoutTransform((state) => ({
          ...state,
          tabs: state.tabs.map((t) =>
            withPaneTabAdded(t, 'p', 'workers', () => 'remote'),
          ),
        }))(server)
        throw new Error('conflict')
      }
      server = value
    },
  })
  const optimistic = writer.enqueue(
    workspaceLayoutTransform((state) => ({
      ...state,
      tabs: state.tabs.map(edit),
    })),
  )
  await writer.whenIdle()
  const [next] = parseWorkspaceTabs(server)
  expect(writes).toBe(2)
  expect(next.paneStacks).toEqual(parseWorkspaceTabs(optimistic)[0].paneStacks)
  expect(tabPaneIds(next)).toEqual(['c', 'p', 'stable'])
  expect(paneTabIds(next)).toEqual(['c', 'p', 'web', 'remote', 'ide'])
})
