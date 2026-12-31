// @vitest-environment jsdom

import type { ChatListItem, ChatListProps, Host, LookOffer } from '@iii-dev/console-ui'
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, expect, it, vi } from 'vitest'
import ByStatus from '../list'
import setup from '../page'
import OnlyTitles from '../titles'

vi.mock('@iii-dev/console-ui', async () => ({
  uiClasses: (await import('@iii-dev/console-ui/ui-classes')).default,
  ShadcnButton: 'button',
  EmptyState: ({ title }: { title: string }) => <p>{title}</p>,
}))

function chats(state: ChatListItem['state'], count: number): ChatListItem[] {
  return Array.from({ length: count }, (_, i) => ({
    id: `${state}-${i}`,
    state,
    title: 'Chat',
    kind: 'chat',
    parentId: null,
    projectId: null,
    folder: null,
    createdAt: i,
    updatedAt: i,
    pinned: false,
    archived: false,
  }))
}

const container = document.createElement('div')
let root: ReturnType<typeof createRoot> | undefined
function render(List: typeof ByStatus, items: ChatListItem[]) {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  root = createRoot(container)
  const props: ChatListProps = {
    chats: items,
    activeId: null,
    narrow: false,
    projects: [],
    actions: { open: vi.fn(), create: vi.fn() },
    Row: ({ chatId, compact }) => <div data-chat={chatId} data-compact={compact} />,
    Section: ({ id, title, chatIds, children }) => (
      <section id={id} aria-label={title}>
        <h2>
          {title} {chatIds.length}
        </h2>
        {children}
      </section>
    ),
  }
  act(() => root?.render(<List {...props} />))
}

afterEach(() => {
  act(() => root?.unmount())
  root = undefined
  vi.unstubAllGlobals()
  vi.useRealTimers()
})

it('offers both lists and loads each only when requested', async () => {
  const lists: LookOffer[] = []
  const importModule = vi.fn().mockResolvedValue({ default: OnlyTitles })
  setup({ looks: { offer: (_: string, list: LookOffer) => lists.push(list) }, importModule } as unknown as Host)
  expect(lists.map((list) => list.title)).toEqual(['By what they do', 'Only titles'])
  expect(importModule).not.toHaveBeenCalled()
  await lists[1].load()
  expect(importModule.mock.calls).toEqual([['chat-lists/titles.js']])
  await lists[0].load()
  expect(importModule.mock.calls[1]).toEqual(['chat-lists/list.js'])
})

it('retries a late registration and gives a persistent failure back to the console', async () => {
  vi.useFakeTimers()
  const lists: LookOffer[] = []
  const importModule = vi.fn().mockRejectedValue(new Error('missing'))
  setup({ looks: { offer: (_: string, list: LookOffer) => lists.push(list) }, importModule } as unknown as Host)
  const result = expect(lists[0].load()).rejects.toThrow('missing')
  await vi.advanceTimersByTimeAsync(400)
  await result
  expect(importModule).toHaveBeenCalledTimes(3)
})

it('leaves consoles without looks or modules alone', () => {
  const offer = vi.fn()
  setup({} as Host)
  setup({ looks: { offer } } as unknown as Host)
  setup({ importModule: vi.fn() } as unknown as Host)
  expect(offer).not.toHaveBeenCalled()
})

it('names each section, counts all its chats and expands only the requested section', () => {
  render(ByStatus, [...chats('working', 55), ...chats('failed', 103)])
  const groups = container.querySelectorAll('section')
  expect(Array.from(groups, (group) => group.getAttribute('aria-label'))).toEqual(['Failed', 'Working'])
  expect(Array.from(groups, (group) => group.querySelector('h2')?.textContent)).toEqual(['Failed 103', 'Working 55'])
  const counts = () => Array.from(groups, (group) => group.querySelectorAll('[data-chat]').length)
  expect(counts()).toEqual([50, 50])
  const more = groups[0].querySelector('button')!
  expect(more.textContent).toBe('53 more')
  act(() => more.click())
  expect(counts()).toEqual([100, 50])
  expect(more.textContent).toBe('3 more')
  act(() => more.click())
  expect(counts()).toEqual([103, 50])
  expect(groups[0].querySelector('button')).toBeNull()
  expect(groups[1].querySelector('button')?.textContent).toBe('5 more')
})

it('places the console rows in one list with no headings and a final partial step', () => {
  const items = chats('idle', 51)
  items[0].pinned = true
  render(OnlyTitles, items)
  expect(container.querySelectorAll('[data-compact="false"]')).toHaveLength(0)
  expect(container.querySelectorAll('[data-compact="true"]').length).toBeGreaterThan(0)
  expect(container.querySelector('h1,h2,h3,h4,h5,h6,[role=heading]')).toBeNull()
  const ids = () => Array.from(container.querySelectorAll('[data-chat]'), (row) => row.getAttribute('data-chat'))
  expect(ids()).toHaveLength(50)
  expect(ids().slice(0, 3)).toEqual(['idle-0', 'idle-50', 'idle-49'])
  const more = container.querySelector('button')!
  expect(more.textContent).toBe('1 more')
  act(() => more.click())
  expect(ids()).toHaveLength(51)
  expect(container.querySelector('button')).toBeNull()
})

for (const List of [ByStatus, OnlyTitles]) {
  it(`${List.name} shows the empty message when all chats are hidden`, () => {
    const items = chats('waiting', 2)
    items[0].archived = true
    items[1].parentId = items[0].id
    render(List, items)
    expect(container.textContent).toBe('No chats yet.')
  })
}
