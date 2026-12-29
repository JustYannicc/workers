import { type ChatListProps, uiClasses } from '@iii-dev/console-ui'
import { useMemo } from 'react'
import { visibleChats } from './src/lists'
import { NoChats, Rows } from './src/Rows'

export default function OnlyTitles({ chats, Row, narrow }: ChatListProps) {
  const ordered = useMemo(() => visibleChats(chats), [chats])
  if (!ordered.length) return <NoChats />
  return (
    <div className={uiClasses.list}>
      <Rows chats={ordered} Row={Row} narrow={narrow} compact />
    </div>
  )
}
