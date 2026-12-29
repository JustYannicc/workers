import { type ChatListProps, uiClasses } from '@iii-dev/console-ui'
import { useMemo } from 'react'
import { sections } from './src/lists'
import { NoChats, Rows } from './src/Rows'

export default function ByStatus({ chats, Row, narrow }: ChatListProps) {
  const groups = useMemo(() => sections(chats), [chats])
  if (!groups.length) return <NoChats />
  return (
    <div className={uiClasses.list}>
      {groups.map((group) => (
        <section className={uiClasses.listGroup} key={group.name} aria-label={group.name}>
          <h2 className={uiClasses.listGroupLabel}>
            {group.name} <span>{group.chats.length}</span>
          </h2>
          <Rows chats={group.chats} Row={Row} narrow={narrow} />
        </section>
      ))}
    </div>
  )
}
