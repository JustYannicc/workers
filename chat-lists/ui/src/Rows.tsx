import { type ChatListProps, EmptyState, ShadcnButton } from '@iii-dev/console-ui'
import { useState } from 'react'
import { page } from './lists'

export function NoChats() {
  return <EmptyState compact title="No chats yet." description="" />
}

export function Rows({ chats, Row, narrow }: Pick<ChatListProps, 'chats' | 'Row' | 'narrow'>) {
  const [steps, setSteps] = useState(1)
  const { rows, remaining } = page(chats, steps)
  return (
    <>
      {rows.map((chat) => (
        <Row key={chat.id} chatId={chat.id} />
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
