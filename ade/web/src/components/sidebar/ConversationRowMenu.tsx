import { Layers, Mail, Plus, X } from '@iii-workers/icons'
import { ChatMenuItem } from '@/components/ui/ChatMenu'
import type { ConversationRowProps } from './ConversationRow'
import { SettleMenuEntry } from './RowSettle'
import { SnoozeMenuEntry } from './RowSnooze'

/** What a chat's row offers in its menu: from its ⋯ and by a right-click. */
export function ConversationRowMenu({
  onNewChatHere,
  onMarkUnread,
  snooze,
  settle,
  group,
}: Pick<
  ConversationRowProps,
  'onNewChatHere' | 'onMarkUnread' | 'snooze' | 'settle' | 'group'
>) {
  return (
    <>
      {onNewChatHere ? (
        <ChatMenuItem onClick={onNewChatHere}>
          <Plus aria-hidden />
          New chat in this folder
        </ChatMenuItem>
      ) : null}
      {onMarkUnread ? (
        <ChatMenuItem onClick={onMarkUnread}>
          <Mail aria-hidden />
          Mark unread
        </ChatMenuItem>
      ) : null}
      {snooze ? <SnoozeMenuEntry {...snooze} /> : null}
      {settle ? <SettleMenuEntry {...settle} /> : null}
      {group ? (
        <ChatMenuItem onClick={group.onAsk}>
          <Layers aria-hidden />
          {group.grouped ? 'Move to group…' : 'Add to group…'}
        </ChatMenuItem>
      ) : null}
      {group?.grouped ? (
        <ChatMenuItem onClick={(event) => group.onLeave(event.detail === 0)}>
          <X aria-hidden />
          Remove from group
        </ChatMenuItem>
      ) : null}
    </>
  )
}
