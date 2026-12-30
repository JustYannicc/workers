// @vitest-environment jsdom
import { afterEach, expect, it } from 'vitest'
import * as previousView from './__fixtures__/flat-chat-view'
import * as old from './__fixtures__/flat-layout'
import { parseChatPanels } from './chat-panels'
import { projectTab } from './chat-panels-view'
import {
  neighborPane,
  paneColumns,
  readStacks,
  visualOrder,
} from './pane-stacks'
import { paneTabIds } from './pane-tabs'
import {
  MAX_COLUMNS,
  parseWorkspaceTabs,
  type WorkspaceTab,
} from './workspace-tabs'

const group = [
  { paneId: 'b', weight: 3 },
  { paneId: 'a', weight: 1 },
]
const tab: WorkspaceTab = {
  id: 'home',
  screens: ['chat', 'traces', 'workers'],
  paneIds: ['c', 'a', 'b'],
  sizes: [0.5, 0.25, 0.25],
  paneStacks: [group],
  paneTabs: {
    a: [
      { id: 'a', screen: 'traces' },
      { id: 'file', screen: 'ext:ide' },
    ],
  },
}

afterEach(() => localStorage.removeItem('iii-workspace-tabs'))

it('places a stack at its first slot and orders rows by frame id', () => {
  const columns = paneColumns(tab)
  expect(columns.map((c) => c.width)).toEqual([0.5, 0.5])
  expect(columns[1].rows.map((r) => [r.index, r.top, r.height])).toEqual([
    [2, 0, 0.75],
    [1, 0.75, 0.25],
  ])
  expect(visualOrder(tab)).toEqual([0, 2, 1])
  expect(neighborPane(tab, 'c', 'right')).toBe('b')
  expect(neighborPane(tab, 'a', 'left')).toBe('c')
  expect(neighborPane(tab, 'b', 'right')).toBeUndefined()
})

it('rejects malformed and overlapping groups without hiding any pane', () => {
  for (const raw of [
    null,
    {},
    [null],
    [[null, {}]],
    [group.slice(1)],
    [[group[0], group[0]]],
    ...[0, -1, NaN, Infinity, '3'].map((weight) => [
      [group[0], { paneId: 'a', weight }],
    ]),
  ]) {
    const [parsed] = parseWorkspaceTabs({ tabs: [{ ...tab, paneStacks: raw }] })
    expect(readStacks(parsed)).toEqual([])
    expect(visualOrder(parsed)).toEqual([0, 1, 2])
  }
  const other = [group[0], { paneId: 'c', weight: 2 }]
  expect(readStacks({ ...tab, paneStacks: [group, other] })).toEqual([group])
})

it('counts frames, even with 64 slots or no stored ids', () => {
  const full = {
    id: 'x',
    screens: Array(MAX_COLUMNS).fill(null),
    paneStacks: [
      [
        { paneId: 'x:pane:63', weight: 1 },
        { paneId: 'x:pane:0', weight: 1 },
      ],
    ],
  }
  expect(paneColumns(full)).toHaveLength(MAX_COLUMNS - 1)
  expect(new Set(visualOrder(full)).size).toBe(MAX_COLUMNS)
  expect(visualOrder(full).slice(0, 3)).toEqual([63, 0, 1])
})

const mixed = {
  ...tab,
  paneStacks: [[...group, { paneId: 'owned', weight: 2 }]],
}
const document = {
  tabs: [mixed],
  activeTabId: 'home',
  chatPanels: {
    chat: {
      at: 3,
      panels: [{ id: 'owned', screen: 'ext:ide', side: 'right', size: 0.2 }],
    },
  },
}

it('projects duplicates for different owners and restores hidden weights', () => {
  const all = parseChatPanels(document)
  const rows = (id: string) =>
    paneColumns(projectTab(mixed, all, [{ paneId: 'c', chatId: id }]))[1].rows
  expect(rows('chat').map((r) => r.height)).toEqual([3 / 6, 1 / 6, 2 / 6])
  expect(rows('other').map((r) => r.height)).toEqual([0.75, 0.25])
  expect(rows('chat').map((r) => r.paneId)).toEqual(['b', 'a', 'owned'])
})

it.each(['online', 'offline'])(
  'round-trips a resize through the earlier %s console',
  (mode) => {
    const resize: old.WorkspaceTransform = (state) => ({
      ...state,
      tabs: state.tabs.map((t) => ({ ...t, sizes: [0.4, 0.3, 0.3] })),
    })
    const flat = old.parseWorkspaceTabs(document)[0]
    expect(flat.screens).toEqual(['chat', 'traces', 'workers'])
    const key = 'iii-workspace-tabs'
    function offline() {
      localStorage.setItem(key, JSON.stringify(document))
      old.persistLocal(resize(old.loadLocal()))
      return JSON.parse(localStorage.getItem(key) ?? '{}')
    }
    const saved =
      mode === 'online'
        ? old.workspaceLayoutTransform(resize)(document)
        : offline()
    const [again] = parseWorkspaceTabs(saved)
    expect(again.paneStacks).toEqual(mixed.paneStacks)
    expect(again.sizes).toEqual([0.4, 0.3, 0.3])
    const drawn = projectTab(again, parseChatPanels(saved), [
      { paneId: 'c', chatId: 'chat' },
    ])
    expect(paneTabIds(drawn)).toEqual(['c', 'owned', 'a', 'file', 'b'])
    expect(visualOrder(drawn)).toEqual([0, 3, 2, 1])
  },
)

it('keeps a stack across a resize of a chat panel in the flat console', () => {
  const shown = [{ paneId: 'c', chatId: 'chat' }]
  const layout = {
    ...document,
    tabs: [
      { ...tab, paneStacks: [[group[0], { paneId: 'owned', weight: 2 }]] },
    ],
  }
  const resize = previousView.inChatView(
    (state) => ({
      ...state,
      tabs: state.tabs.map((flat) => {
        expect(flat.screens).toEqual(['chat', 'ext:ide', 'traces', 'workers'])
        return { ...flat, sizes: [0.3, 0.3, 0.2, 0.2] }
      }),
    }),
    { shown: { home: shown }, asking: 'chat', isShared: () => true },
  )
  const saved = old.workspaceLayoutTransform(resize)(layout)
  const [again] = parseWorkspaceTabs(saved)
  const drawn = projectTab(again, parseChatPanels(saved), shown)
  expect(again.paneStacks).toEqual(layout.tabs[0].paneStacks)
  expect(drawn.paneChats).toEqual({ owned: 'chat' })
  expect(drawn.sizes?.[1]).toBeCloseTo(0.3)
  expect(paneTabIds(drawn)).toEqual(['c', 'owned', 'a', 'file', 'b'])
  expect(paneColumns(drawn)[1].rows.map((r) => r.paneId)).toEqual([
    'b',
    'owned',
  ])
})
