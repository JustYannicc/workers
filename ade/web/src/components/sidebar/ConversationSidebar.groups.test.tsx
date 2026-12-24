// @vitest-environment jsdom
import { act, useMemo, useState } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ChatGrouping } from '@/hooks/use-chat-grouping'
import type { ChatGroup } from '@/lib/chat-groups'
import { tellListFailure, useListFailure } from '@/lib/list-failure'
import { PINNED_CONVERSATIONS_KEY } from '@/lib/pinned-conversations'
import { currentUndo } from '@/lib/undo-offers'
import type { Conversation } from '@/types/chat'
import { useGroupActions } from '../chat/use-group-actions'
import { ConversationSidebar } from './ConversationSidebar'

const chat = (id: string, extra: Partial<Conversation> = {}): Conversation => ({
  id,
  title: id,
  model: null,
  messages: [],
  createdAt: 1,
  updatedAt: 1,
  ...extra,
})
const group = (id: string, position = 0, extra: Partial<ChatGroup> = {}) => ({
  id,
  name: id,
  position,
  revision: 1,
  ...extra,
})
const [red, blue] = [group('Red', 1), group('Blue', 2)]

let root: Root
let host: HTMLElement
let shown: Conversation[]
let show: (conversations: Conversation[]) => void
let failure: string | null
let calls: string[]
let refuses: unknown
let others: ChatGroup[]
let newChats: [string, string | undefined][]
let snoozed: [readonly string[], object][]

/** An engine that keeps the groups on the chats that are shown. */
const grouping: ChatGrouping = {
  available: true,
  save: async (saved, joining, over) => {
    calls.push(`save ${saved.name} ${joining.join()}`.trim())
    if (refuses) return { error: refuses }
    const next = { ...saved, revision: (over?.revision ?? 0) + 1 }
    show(
      shown.map((c) =>
        c.chatGroup?.id === saved.id || joining.includes(c.id)
          ? { ...c, chatGroup: next }
          : c,
      ),
    )
    return {}
  },
  assign: async (ids, to) => {
    calls.push(`assign ${ids.join()} ${to?.name ?? '-'}`)
    if (refuses) return { error: refuses }
    show(shown.map((c) => (ids.includes(c.id) ? { ...c, chatGroup: to } : c)))
    return {}
  },
  remove: async (gone) => {
    calls.push(`remove ${gone.name}`)
    if (refuses) return { error: refuses, members: [] }
    const members = shown
      .filter((c) => c.chatGroup?.id === gone.id)
      .map((c) => c.id)
    show(
      shown.map((c) =>
        members.includes(c.id) ? { ...c, chatGroup: undefined } : c,
      ),
    )
    return { members }
  },
  list: async () => others.map((g) => ({ ...g, session_ids: [] })),
}

function List({
  available,
  activeId,
  snooze,
}: {
  available: boolean
  activeId: string | null
  snooze: boolean
}) {
  const [conversations, setConversations] = useState(shown)
  show = (next) => {
    shown = next
    setConversations(next)
  }
  failure = useListFailure()
  const groups = useGroupActions(
    useMemo(() => ({ ...grouping, available }), [available]),
    conversations,
  )
  return (
    <ConversationSidebar
      conversations={conversations}
      groups={groups}
      snooze={
        snooze
          ? {
              available: true,
              snooze: (ids, to) => snoozed.push([ids, to]),
              wake: vi.fn(),
            }
          : undefined
      }
      onCreateInGroup={(to, folder) => newChats.push([to.name, folder])}
      activeId={activeId}
      onSelect={vi.fn()}
      onRename={vi.fn()}
      onRemove={vi.fn()}
    />
  )
}
function render(
  conversations: Conversation[],
  options: Partial<Parameters<typeof List>[0]> = {},
) {
  shown = conversations
  act(() =>
    root.render(
      <TooltipProvider>
        <List available activeId={null} snooze={false} {...options} />
      </TooltipProvider>,
    ),
  )
}

const row = (title: string) =>
  host.querySelector<HTMLElement>(`[aria-label="open ${title}"]`)
const ids = () =>
  [...host.querySelectorAll('[data-conversation-id]')].map((r) =>
    r.getAttribute('data-conversation-id'),
  )
/** The list from top to bottom: headings in brackets, then chats. */
const outline = () =>
  [
    ...host.querySelectorAll<HTMLElement>(
      '[data-chat-group-header], .conversation-group-header, [data-conversation-id]',
    ),
  ].map((el) =>
    el.dataset.conversationId
      ? el.dataset.conversationId
      : `[${el.textContent}]`,
  )
const heading = (name: string) =>
  [...host.querySelectorAll<HTMLElement>('[data-chat-group-header]')].find(
    (el) => el.textContent?.includes(name),
  )
const settle = () =>
  act(async () => void (await new Promise((resolve) => setTimeout(resolve, 5))))
const click = async (el: Element | null | undefined, detail = 1) => {
  await act(async () => {
    if (!el) throw new Error('nothing to click')
    el.dispatchEvent(new MouseEvent('click', { bubbles: true, detail }))
  })
  await settle()
}
const menuOf = (el: Element | null | undefined) =>
  act(async () => {
    el?.dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true }),
    )
  })
const line = (text: string) =>
  [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find(
    (item) => item.textContent?.startsWith(text),
  )
const dialog = () => document.querySelector<HTMLElement>('[role="dialog"]')
const button = (text: string) =>
  [...(dialog()?.querySelectorAll('button') ?? [])].find(
    (b) => b.textContent === text,
  )
const write = (field: HTMLInputElement | null | undefined, value: string) =>
  act(async () => {
    if (!field) throw new Error('no field')
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      'value',
    )?.set?.call(field, value)
    field.dispatchEvent(new Event('input', { bubbles: true }))
  })
const nameField = () =>
  dialog()?.querySelector<HTMLInputElement>('input[maxlength]')
const drag = async (from: Element | null, ...over: (Element | null)[]) => {
  const send = (type: string, el: Element | null) =>
    act(async () => {
      const event = new Event(type, { bubbles: true, cancelable: true })
      Object.assign(event, { dataTransfer: { types: [], setData: () => {} } })
      el?.dispatchEvent(event)
      await new Promise((resolve) => setTimeout(resolve, 20))
      return event.defaultPrevented
    })
  await send('dragstart', from)
  let allowed = false
  for (const el of over) allowed = await send('dragover', el)
  if (allowed) await send('drop', over.at(-1) ?? null)
  await send('dragend', from)
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('matchMedia', () => ({
    matches: true,
    addEventListener: () => {},
    removeEventListener: () => {},
  }))
  calls = []
  newChats = []
  snoozed = []
  others = []
  refuses = undefined
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => {
    while (currentUndo()) currentUndo()?.undo()
    root.unmount()
    tellListFailure(null)
  })
  host.remove()
  localStorage.clear()
  vi.unstubAllGlobals()
})

describe('groups in the list', () => {
  const chats = [
    chat('plain'),
    chat('b1', { chatGroup: blue }),
    chat('r1', { chatGroup: red, workingDir: '/work/x' }),
    chat('sub', { parentId: 'r1', status: 'working' }),
    chat('r2', { chatGroup: red, workingDir: '/work/y' }),
  ]

  it.each(['none', 'recent', 'project', 'harness'])(
    'lead every grouping, each chat once: %s',
    (grouping) => {
      localStorage.setItem('iii-chat-grouping-chosen', '1')
      localStorage.setItem('iii-chat-list-view', JSON.stringify({ grouping }))
      render(chats)
      expect(outline().slice(0, 6)).toEqual([
        '[Red2]',
        'r1',
        'sub',
        'r2',
        '[Blue1]',
        'b1',
      ])
      expect(ids().filter((id) => id === 'plain')).toHaveLength(1)
      expect(ids()).toHaveLength(5)
    },
  )

  it('hold still while their chats work and finish', () => {
    render(chats)
    act(() =>
      show(
        shown.map((c) =>
          c.id === 'b1' ? { ...c, status: 'working', updatedAt: 99 } : c,
        ),
      ),
    )
    expect(outline()[0]).toBe('[Red2]')
  })

  it('show folded what is most urgent, and the open chat', async () => {
    const asks = chats.map((c) =>
      c.id === 'r2' ? { ...c, needsYou: 'question' as const } : c,
    )
    render(asks, { activeId: 'r2' })
    await click(heading('Red')?.querySelector('button'))
    expect(outline().slice(0, 2)).toEqual(['[RedInput]', 'r2'])
    act(() => show(chats))
    // Its sub-agent works.
    expect(outline()[0]).toBe('[RedWorking]')
    act(() => show(chats.filter((c) => c.id !== 'sub')))
    expect(outline()[0]).toBe('[Red2]')
  })

  it('stand under Pinned with one pinned chat, but for those that sleep', async () => {
    localStorage.setItem(PINNED_CONVERSATIONS_KEY, '["b1","plain"]')
    const sleeps = chat('b2', { chatGroup: blue, snoozed: { at: 1 } })
    render([...chats, sleeps], { snooze: true })
    expect(outline()).toEqual([
      '[Pinned2]',
      'plain',
      '[Blue1]',
      'b1',
      '[Red2]',
      'r1',
      'sub',
      'r2',
      '[Snoozed1]',
    ])
    await click(host.querySelector('.conversation-group-header'))
    expect(outline().slice(0, 2)).toEqual(['[Pinned2]', '[Red2]'])
  })

  it('are nowhere on an engine without them', async () => {
    render([chat('a')], { available: false })
    await menuOf(row('a'))
    expect(line('Add to group')).toBeUndefined()
    expect(row('a')?.getAttribute('draggable')).toBeNull()
  })
})

describe('into a group and out of it', () => {
  it('by a name, which makes one', async () => {
    render([chat('a'), chat('r', { chatGroup: red })])
    await menuOf(row('a'))
    await click(line('Add to group…'))
    expect(button('Create group')?.disabled).toBe(true)
    await write(nameField(), ' Next up ')
    await click(button('Create group'))
    expect(calls).toEqual(['save Next up a'])
    // On top, as a new one is.
    expect(outline().slice(0, 2)).toEqual(['[Next up1]', 'a'])
    expect(dialog()).toBeNull()
  })

  it('by the name of one there is, whatever the capitals', async () => {
    others = [group('Old', 5)]
    render([chat('a'), chat('r', { chatGroup: red })])
    await menuOf(row('a'))
    await click(line('Add to group…'))
    await write(nameField(), 'RED')
    await click(button('Add to group'))
    expect(calls).toEqual(['assign a Red'])
    await menuOf(row('a'))
    await click(line('Move to group…'))
    // Not the one it is in; one with only archived chats is there as well.
    expect(dialog()?.textContent).toContain('Old')
    expect(dialog()?.textContent).not.toContain('Red')
    await write(nameField(), 'old')
    await click(button('Move to group'))
    // It has no chat in the list, so it comes with all it is.
    expect(calls.at(-1)).toBe('save Old a')
  })

  it('stays open with the reason when the engine refuses', async () => {
    refuses = new Error('a name on one line')
    render([chat('a')])
    await menuOf(row('a'))
    await click(line('Add to group…'))
    await write(nameField(), 'New')
    await click(button('Create group'))
    expect(dialog()?.querySelector('[role="alert"]')?.textContent).toBe(
      'a name on one line',
    )
    expect(currentUndo()).toBeNull()
  })

  it('by the menu, with an undo that brings the ended group back whole', async () => {
    const whole = group('Red', 7, { icon: 'R', color: 'rose' })
    render([chat('a', { chatGroup: whole }), chat('b')])
    await menuOf(row('a'))
    await click(line('Remove from group'))
    expect(heading('Red')).toBeUndefined()
    await act(async () => currentUndo()?.undo())
    expect(calls).toEqual(['assign a -', 'save Red a'])
    expect(shown[0].chatGroup).toEqual(whole)
  })

  it('by drag, onto the heading or between its chats, and out anywhere else', async () => {
    render([
      chat('a'),
      chat('b'),
      chat('r', { chatGroup: red }),
      chat('l', { chatGroup: blue }),
    ])
    await drag(row('a'), heading('Red') ?? null)
    expect(calls).toEqual(['assign a Red'])
    await drag(row('b'), row('r'))
    expect(calls.at(-1)).toBe('assign b Red')
    // Within its own group nothing happens.
    await drag(row('b'), row('r'))
    expect(calls).toHaveLength(2)
    await drag(row('b'), row('l'))
    expect(calls.at(-1)).toBe('assign b Blue')
    await act(async () => show([...shown, chat('plain')]))
    await drag(row('b'), row('plain'))
    expect(calls.at(-1)).toBe('assign b -')
  })

  it('moves no pin when a pinned chat is dropped on a group', async () => {
    localStorage.setItem(PINNED_CONVERSATIONS_KEY, '["a","b"]')
    render([chat('a'), chat('b'), chat('r', { chatGroup: red })])
    await drag(row('a'), row('b'), heading('Red') ?? null)
    expect(calls).toEqual(['assign a Red'])
    expect(localStorage.getItem(PINNED_CONVERSATIONS_KEY)).toBe('["a","b"]')
  })

  it('is nothing for a sub-agent or a side chat by itself', async () => {
    render([chat('alone', { parentId: 'far' })])
    await menuOf(row('alone'))
    expect(line('Add to group')).toBeUndefined()
  })
})

describe('the heading’s menu', () => {
  const two = [
    chat('r1', { chatGroup: red, workingDir: '/work/x' }),
    chat('r2', { chatGroup: red, workingDir: '/work/x/' }),
    chat('b1', { chatGroup: blue }),
  ]

  it('ungroups, and brings all of them back', async () => {
    render(two)
    await menuOf(heading('Red'))
    await click(line('Ungroup'))
    expect(outline().slice(0, 2)).toEqual(['[Blue1]', 'b1'])
    expect(currentUndo()?.text).toBe('“Red” ungrouped')
    await act(async () => currentUndo()?.undo())
    expect(calls).toEqual(['remove Red', 'save Red r1,r2'])
    expect(outline()[0]).toBe('[Red2]')
  })

  it('pins its chats together, and takes that back as one', async () => {
    render(two)
    await menuOf(heading('Blue'))
    await click(line('Pin group'))
    expect(outline().slice(0, 3)).toEqual(['[Pinned1]', '[Blue1]', 'b1'])
    await menuOf(heading('Red'))
    await click(line('Pin group'))
    expect(outline()[0]).toBe('[Pinned3]')
    await menuOf(heading('Red'))
    await click(line('Unpin group'))
    expect(outline()[0]).toBe('[Pinned1]')
    await act(async () => currentUndo()?.undo())
    expect(outline()[0]).toBe('[Pinned3]')
  })

  it('snoozes the chats under it', async () => {
    render(two, { snooze: true })
    await menuOf(heading('Red'))
    await click(line('Snooze group'))
    await act(async () => void (await new Promise((r) => setTimeout(r, 250))))
    await click(line('Indefinitely'))
    expect(snoozed).toEqual([[['r1', 'r2'], {}]])
  })

  it('archives what it can, and names the rest', async () => {
    const archive = {
      available: true,
      chats: [],
      below: [],
      hasMore: false,
      loading: false,
      failed: false,
      load: vi.fn(),
      set: vi.fn(async () => ({ archived: true })),
      bringBack: vi.fn(),
    }
    shown = [two[0], { ...two[1], status: 'working' }]
    function Plain() {
      failure = useListFailure()
      return (
        <ConversationSidebar
          conversations={shown}
          archive={archive as never}
          groups={useGroupActions(grouping, shown)}
          activeId={null}
          onSelect={vi.fn()}
          onRename={vi.fn()}
          onRemove={vi.fn()}
        />
      )
    }
    act(() =>
      root.render(
        <TooltipProvider>
          <Plain />
        </TooltipProvider>,
      ),
    )
    await menuOf(heading('Red'))
    await click(line('Archive group'))
    expect(archive.set.mock.calls).toEqual([['r1', true]])
    expect(failure).toBe('Not archived: “r2” still works')
  })

  it('starts a chat in the folder they share, or asks which', async () => {
    render(two)
    await menuOf(heading('Red'))
    await click(line('New chat in group'))
    expect(newChats).toEqual([['Red', '/work/x']])
    act(() => show([two[0], { ...two[1], workingDir: '/work/y' }]))
    await menuOf(heading('Red'))
    await click(line('New chat in group'))
    await act(async () => void (await new Promise((r) => setTimeout(r, 250))))
    await click(line('y'))
    expect(newChats.at(-1)).toEqual(['Red', '/work/y'])
  })

  it('moves the group, by menu, keyboard and drag', async () => {
    render(two)
    await menuOf(heading('Red'))
    await click(line('Move down'))
    expect(outline()[0]).toBe('[Blue1]')
    await act(async () => {
      heading('Red')
        ?.querySelector('button')
        ?.dispatchEvent(
          new KeyboardEvent('keydown', {
            key: 'ArrowUp',
            altKey: true,
            bubbles: true,
          }),
        )
    })
    await settle()
    expect(outline()[0]).toBe('[Red2]')
    expect(calls).toEqual(['save Red', 'save Red'])
    await drag(heading('Red') ?? null, heading('Blue') ?? null)
    expect(outline()[0]).toBe('[Blue1]')
  })
})

describe('editing a group', () => {
  const edit = async (chats: Conversation[]) => {
    render(chats)
    await menuOf(heading('Red'))
    await click(line('Edit group'))
  }

  it('changes name, icon and colour in one call', async () => {
    await edit([chat('r', { chatGroup: red })])
    await write(nameField(), 'Ruby')
    await write(dialog()?.querySelectorAll<HTMLInputElement>('input')[1], 'abc')
    expect(button('Save')?.disabled).toBe(true)
    await write(dialog()?.querySelectorAll<HTMLInputElement>('input')[1], 'rb')
    await click(dialog()?.querySelector('[aria-label="Rose"]'))
    await click(button('Save'))
    expect(calls).toEqual(['save Ruby'])
    expect(shown[0].chatGroup).toEqual({
      id: 'Red',
      name: 'Ruby',
      icon: 'RB',
      color: 'rose',
      position: 1,
      revision: 2,
    })
    expect(
      heading('Ruby')?.querySelector('[data-group-color]')?.textContent,
    ).toBe('RB')
  })

  it('refuses the name of another group', async () => {
    await edit([chat('r', { chatGroup: red }), chat('b', { chatGroup: blue })])
    await write(nameField(), 'blue')
    await click(button('Save'))
    expect(calls).toEqual([])
    expect(dialog()?.textContent).toContain('already a group with this name')
  })

  it('shows what another device made of it, and loses nothing', async () => {
    await edit([chat('r', { chatGroup: red })])
    await write(nameField(), 'Mine')
    const theirs = { ...red, name: 'Theirs', revision: 2 }
    act(() => show([chat('r', { chatGroup: theirs })]))
    await click(button('Save'))
    expect(calls).toEqual([])
    expect(dialog()?.textContent).toContain('it is “Theirs” now')
    expect(nameField()?.value).toBe('Mine')
    await click(button('Save'))
    expect(calls).toEqual(['save Mine'])
    expect(shown[0].chatGroup?.revision).toBe(3)
  })
})
