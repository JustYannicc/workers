import { type ChatListProps, uiClasses } from '@iii-dev/console-ui'
import { useMemo } from 'react'
import { sections } from './src/lists'
import { NoChats, Rows } from './src/Rows'

export default function ByStatus({ chats, Row, Section, narrow }: ChatListProps) {
  const groups = useMemo(() => sections(chats), [chats])
  if (!groups.length) return <NoChats />
  return (
    <div className={uiClasses.list}>
      {groups.map(({ state, title, chats }) => (
        <Section key={state} id={state} title={title} chatIds={chats.map((chat) => chat.id)}>
          <Rows chats={chats} Row={Row} narrow={narrow} />
        </Section>
      ))}
    </div>
  )
}
