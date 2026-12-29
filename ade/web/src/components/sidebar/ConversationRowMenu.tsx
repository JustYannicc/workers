import { Layers, Mail, X } from '@iii-workers/icons'
import { ChatMenuItem } from '@/components/ui/ChatMenu'
import type { ConversationRowProps } from './ConversationRow'
import { SettleMenuEntry } from './RowSettle'
import { SnoozeMenuEntry } from './RowSnooze'

/** What a chat's row offers in its menu: from its ⋯ and by a right-click. */
export function ConversationRowMenu({
  onMarkUnread,
  snooze,
  settle,
  group,
}: Pick<ConversationRowProps, 'onMarkUnread' | 'snooze' | 'settle' | 'group'>) {
  return (
    <>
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
