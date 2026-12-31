import { type ChatListProps, EmptyState, ShadcnButton } from '@iii-dev/console-ui'
import { useState } from 'react'
import { page } from './lists'

export function NoChats() {
  return <EmptyState compact title="No chats yet." description="" />
}

export function Rows({
  chats,
  Row,
  narrow,
  compact = false,
}: Pick<ChatListProps, 'chats' | 'Row' | 'narrow'> & {
  /** One line for each chat. */
  compact?: boolean
}) {
  const [steps, setSteps] = useState(1)
  const { rows, remaining } = page(chats, steps)
  return (
    <>
      {rows.map((chat) => (
        <Row key={chat.id} chatId={chat.id} compact={compact} />
      ))}
      {remaining > 0 && (
        <ShadcnButton
          type="button"
          variant="ghost"
          size={narrow ? 'touch' : 'sm'}
          onClick={() => setSteps((n) => n + 1)}
        >
          {remaining} more
        </ShadcnButton>
      )}
    </>
  )
}
