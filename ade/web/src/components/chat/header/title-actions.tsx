import type { ComponentProps } from 'react'
import type { ConversationMenuItems } from '@/components/sidebar/ConversationMenuItems'
import { ConversationRowMenu } from '@/components/sidebar/ConversationRowMenu'
import { type ArchiveHold, archiveHolds } from '@/lib/archive-hold'
import type { SettleView } from '@/lib/chat-settled'
import { approvalHolds } from '@/lib/chat-snooze'
import type { Conversation } from '@/types/chat'
import type { SettleActions } from '../use-settle-actions'
import type { SnoozeActions } from '../use-snooze-actions'

export interface ChatTitleActions {
  conversations: readonly Conversation[]
  pinned: boolean
  archived: boolean
  archiveInEngine: boolean
  onTogglePin: (id: string) => void
  onArchive: (id: string, hold?: ArchiveHold) => void
  snooze: SnoozeActions
  asleep: boolean
  settle: SettleActions
  view: SettleView
}

/** Add the panel's actions to the existing title menu. */
export function titleActionItems(
  id: string,
  actions: ChatTitleActions,
): Partial<ComponentProps<typeof ConversationMenuItems>> {
  const {
    conversations,
    pinned,
    archived,
    archiveInEngine,
    onTogglePin,
    onArchive,
    snooze,
    asleep,
    settle,
    view,
  } = actions
  const hold =
    !archived && archiveInEngine
      ? archiveHolds(conversations).get(id)
      : undefined
  const approval =
    !archived && snooze.available && approvalHolds(conversations).has(id)
  return {
    pinned: archived ? undefined : pinned,
    onTogglePin: archived ? undefined : () => onTogglePin(id),
    archived,
    archivedWith: hold === 'work' ? 'Still working' : undefined,
    onToggleArchive: hold === 'work' ? undefined : () => onArchive(id, hold),
    afterPin: (
      <ConversationRowMenu
        snooze={
          !archived && snooze.available
            ? {
                asleep,
                hold: approval ? 'Needs your approval first' : undefined,
                onSnooze: (to, keyboard) =>
                  snooze.snooze([id], to, { keyboard }),
                onWake: (keyboard) => snooze.wake([id], { keyboard }),
              }
            : undefined
        }
        settle={
          !archived && settle.available
            ? {
                ...view,
                onToggle: (keyboard) =>
                  view.state === 'open'
                    ? settle.settle([id], { keyboard })
                    : settle.reopen([id], { keyboard }),
              }
            : undefined
        }
      />
    ),
  }
}
