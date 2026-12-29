import type { ChatListItem } from '@iii-dev/console-ui'

const headings = {
  'needs-you': 'Needs you',
  failed: 'Failed',
  working: 'Working',
  finished: 'Done',
  waiting: 'Waiting',
  idle: 'Earlier',
} satisfies Record<ChatListItem['state'], string>

export function visibleChats(chats: readonly ChatListItem[]) {
  return chats
    .filter((chat) => !chat.parentId && !chat.archived)
    .sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.updatedAt - a.updatedAt)
}

export function sections(chats: readonly ChatListItem[]) {
  const groups = new Map<string, ChatListItem[]>()
  for (const chat of visibleChats(chats)) {
    const state = chat.state in headings ? chat.state : 'idle'
    const group = groups.get(state)
    if (group) group.push(chat)
    else groups.set(state, [chat])
  }
  return Object.entries(headings).flatMap(([state, title]) => {
    const group = groups.get(state)
    return group ? [{ state, title, chats: group }] : []
  })
}

export function page(chats: readonly ChatListItem[], steps: number) {
  const rows = chats.slice(0, 50 * steps)
  return { rows, remaining: chats.length - rows.length }
}
