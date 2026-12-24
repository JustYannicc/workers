import { type ReactNode, useMemo, useState } from 'react'
import type { ArchiveHold } from '@/lib/archive-hold'
import { type ChatGroup, chatGroupsOf } from '@/lib/chat-groups'
import {
  type ConversationGroup,
  normalizeProjectPath,
} from '@/lib/conversation-groups'
import { tellListFailure } from '@/lib/list-failure'
import type { Conversation } from '@/types/chat'
import type { GroupActions } from '../../chat/use-group-actions'
import type { SnoozeActions } from '../../chat/use-snooze-actions'
import {
  AddToGroupDialog,
  EditGroupDialog,
  type GroupRequest,
} from './GroupDialog'
import type { GroupHeaderActions } from './GroupHeader'
import { useGroupDrag } from './use-group-drag'

const NO_CHATS: readonly Conversation[] = []

/** Everything the chat list does with the person's groups. */
export function useListGroups({
  actions,
  snooze,
  held,
  pinned,
  archivedIds,
  archiveHolds,
  onPin,
  onArchive,
  onNewChat,
  awakeOrder,
  onDragOverGroup,
}: {
  /** Absent on an engine without groups. */
  actions: GroupActions | undefined
  snooze: SnoozeActions | undefined
  /** Every chat this list knows, the archived ones too. */
  held: readonly Conversation[]
  pinned: ReadonlySet<string>
  archivedIds: ReadonlySet<string>
  archiveHolds: ReadonlyMap<string, ArchiveHold>
  /** Pin or unpin a chat, archive one, each with its undo. */
  onPin: (id: string) => void
  onArchive: (id: string) => void
  onNewChat: ((group: ChatGroup, folder?: string) => void) | undefined
  awakeOrder: () => readonly string[]
  onDragOverGroup: () => void
}) {
  const available = actions?.available === true
  const groups = useMemo(
    () => chatGroupsOf(available ? held : NO_CHATS),
    [available, held],
  )
  const groupOf = (id: string) => held.find((c) => c.id === id)?.chatGroup
  /* The last request stays for the dialog's way out. */
  const [asked, setAsked] = useState<{
    key: number
    open: boolean
    request: GroupRequest
  } | null>(null)
  const ask = (request: GroupRequest) =>
    setAsked((last) => ({ key: (last?.key ?? 0) + 1, open: true, request }))

  const drag = useGroupDrag({
    groupOf: (id) => groupOf(id)?.id,
    onEnterGroup: onDragOverGroup,
    join: (id, groupId) => {
      const group = groups.find((candidate) => candidate.id === groupId)
      if (!group) return
      void actions?.join(id, group).then(({ error }) => {
        if (error !== undefined)
          tellListFailure(`The chat did not join “${group.name}”.`)
      })
    },
    leave: (id) => actions?.leave(id),
  })

  /** What the menu of a group's heading does with the chats under it. */
  const headerActions = ({
    chatGroup,
    roots,
  }: ConversationGroup & { chatGroup: ChatGroup }): GroupHeaderActions => {
    const chats = roots.map((node) => node.conversation)
    const pins = chats.filter((c) => pinned.has(c.id))
    return {
      onNewChat:
        onNewChat && ((folder?: string) => onNewChat(chatGroup, folder)),
      onTogglePin: () => {
        for (const chat of pins.length > 0 ? pins : chats) onPin(chat.id)
      },
      onSnooze: snooze?.available
        ? (to, keyboard) =>
            snooze.snooze(
              chats.map((c) => c.id),
              to,
              { order: awakeOrder(), keyboard },
            )
        : undefined,
      onArchive: () => {
        // One that works or asks stays, and is named; the rest goes.
        const held = chats.filter((c) => archiveHolds.has(c.id))
        for (const chat of chats)
          if (!archiveHolds.has(chat.id) && !archivedIds.has(chat.id))
            onArchive(chat.id)
        if (held.length > 0)
          tellListFailure(
            `Not archived: ${held
              .map(
                (c) =>
                  `“${c.title}” ${archiveHolds.get(c.id) === 'work' ? 'still works' : 'waits for you'}`,
              )
              .join(', ')}`,
          )
      },
      onEdit: () => ask({ kind: 'edit', group: chatGroup }),
      onUngroup: (keyboard) => actions?.ungroup(chatGroup, keyboard),
    }
  }

  let dialog: ReactNode = null
  if (asked && actions) {
    const { key, open, request } = asked
    const shared = {
      open,
      onClose: () => setAsked({ ...asked, open: false }),
      groups,
      actions,
    }
    dialog =
      request.kind === 'add' ? (
        <AddToGroupDialog key={key} {...shared} {...request} />
      ) : (
        <EditGroupDialog key={key} {...shared} {...request} />
      )
  }
  return {
    available,
    drag,
    dialog,
    askAdd: (id: string) => ask({ kind: 'add', chat: id, from: groupOf(id) }),
    leave: (id: string, keyboard: boolean) => actions?.leave(id, keyboard),
    /** One step up or down, or beside another heading. */
    move: (
      key: string,
      targetKey: string,
      place: 'before' | 'after',
      keyOf: (group: ChatGroup) => string,
    ) => {
      const id = groups.find((group) => keyOf(group) === key)?.id
      const target = groups.find((group) => keyOf(group) === targetKey)?.id
      if (id && target) actions?.move(id, target, place)
    },
    headerActions,
  }
}

/** The folders the chats run in, the first one's first. */
export function groupFolders(group: Pick<ConversationGroup, 'roots'>) {
  return [
    ...new Set(
      group.roots.flatMap(
        (node) => normalizeProjectPath(node.conversation.workingDir) ?? [],
      ),
    ),
  ]
}
