import { useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { EmptyChatPart } from '@/components/chat/empty-chat/EmptyChatPart'
import { EmptyChatLookLoader } from '@/components/chat/empty-chat/look-state'
import '@/components/chat/empty-chat/own-looks'
import { Starters } from '@/components/chat/empty-chat/Starters'
import { emptyChats, readEmptyChat } from '@/lib/empty-chat'
import type { EmptyChatProps } from '@/types/injectable-ui'
import '@/index.css'

// An empty chat in a look that a made-up worker brings. `?look=` says which.
const which = new URLSearchParams(location.search).get('look') ?? 'list'

function List({ place, rows, Question, Row }: EmptyChatProps) {
  if (place === 'above') return <Question />
  return rows.map(({ id, title }) => (
    <Row key={id} id={id} style={{ display: 'block', padding: 8 }}>
      {title}
    </Row>
  ))
}
/** Draws far over its own area. */
function Wide({ place, Question }: EmptyChatProps) {
  return place === 'above' ? (
    <Question />
  ) : (
    <div
      data-wide=""
      style={{ position: 'fixed', inset: '-500px 0', zIndex: 999 }}
    />
  )
}
function Hidden({ place, Question }: EmptyChatProps) {
  return place === 'above' ? (
    <div style={{ opacity: 0 }}>
      <Question />
    </div>
  ) : (
    <p>mine</p>
  )
}

/** The logo stays, the words under it are cut off. */
function Clipped({ place, Question }: EmptyChatProps) {
  return place === 'above' ? (
    <div style={{ height: 40, overflow: 'hidden' }}>
      <Question />
    </div>
  ) : (
    <p>mine</p>
  )
}
const Ready = ({ place, Question, Rows }: EmptyChatProps) =>
  place === 'above' ? <Question /> : <Rows />

const looks = {
  list: List,
  wide: Wide,
  hidden: Hidden,
  clipped: Clipped,
  ready: Ready,
}
emptyChats.offer(
  readEmptyChat(
    {
      id: 'look',
      title: 'Made up',
      load: async () => ({ default: looks[which as keyof typeof looks] }),
    },
    'mywork',
    'mywork/page.js',
  ),
)
emptyChats.choose('mywork/look')

function Page() {
  const [text, setText] = useState('')
  const box = useRef<HTMLTextAreaElement>(null)
  return (
    <main className="mx-auto max-w-170 p-4">
      <EmptyChatLookLoader />
      <EmptyChatPart
        place="above"
        own={
          <div>
            <div className="size-10 bg-ink" />
            <h1 className="text-2xl">What now?</h1>
          </div>
        }
      />
      <textarea
        ref={box}
        aria-label="Message"
        className="h-20 w-full bg-card"
        value={text}
        onChange={(event) => setText(event.target.value)}
      />
      <Starters
        dormant={text !== ''}
        onPick={(prompt) => {
          setText(prompt)
          box.current?.focus()
        }}
      />
    </main>
  )
}

const root = document.getElementById('root')
if (root) createRoot(root).render(<Page />)
