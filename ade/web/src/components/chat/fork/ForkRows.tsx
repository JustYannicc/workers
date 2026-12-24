import { GitFork } from '@iii-workers/icons'
import { useContext, useState } from 'react'
import { Pressable } from '@/components/ui/Pressable'
import { useMentionView } from '@/lib/mentions/views'
import { WorkerMentionPill } from '../mentions/WorkerMentionPill'
import { ForkContext } from './fork-links'

/** More copies than this at one reply fold into their number. */
const SHOWN = 3

function ChatPill({ id }: { id: string }) {
  return <WorkerMentionPill name="session" id={id} openOnClick />
}

/** Between what was copied and what is new: "Forked from ‹chat›". */
export function ForkedFrom({
  id,
  sameFolder,
}: {
  id: string
  sameFolder: boolean
}) {
  const gone = useMentionView('session', id).status === 'missing'
  return (
    <div
      data-forked-from={id}
      className="my-2 flex w-full min-w-0 items-center gap-3"
    >
      <span className="h-px min-w-4 flex-1 bg-edge" aria-hidden="true" />
      <div className="flex min-w-0 flex-wrap items-center justify-center gap-x-1.5 gap-y-1 font-sans text-xs text-ink-faint">
        <GitFork aria-hidden className="size-4 shrink-0" />
        {gone ? (
          <span>Forked from a deleted chat</span>
        ) : (
          <>
            <span className="shrink-0">Forked from</span>
            <ChatPill id={id} />
            {sameFolder ? <span>· Both work in the same folder</span> : null}
          </>
        )}
      </div>
      <span className="h-px min-w-4 flex-1 bg-edge" aria-hidden="true" />
    </div>
  )
}

/** Under a reply that was forked: the copies made of it. */
function Copies({ ids }: { ids: readonly string[] }) {
  const [open, setOpen] = useState(false)
  if (ids.length > SHOWN && !open) {
    return (
      <Pressable
        onClick={() => setOpen(true)}
        className="inline-flex items-center gap-1.5 rounded-md px-1 py-0.5 font-sans text-xs text-ink-faint hover:bg-surface-hover hover:text-ink max-sm:min-h-control-touch"
      >
        <GitFork aria-hidden className="size-4 shrink-0" />
        {ids.length} forks from here
      </Pressable>
    )
  }
  return ids.map((id) => (
    <div
      key={id}
      data-fork-of-here={id}
      className="flex max-w-full min-w-0 items-center gap-1.5 px-1 py-0.5 font-sans text-xs text-ink-faint max-sm:min-h-control-touch"
    >
      <GitFork aria-hidden className="size-4 shrink-0" />
      <span className="shrink-0">Open fork</span>
      <ChatPill id={id} />
    </div>
  ))
}

/** What stands under one row of the chat; nothing for most of them. */
export function ForkLinesUnder({ messageId }: { messageId: string }) {
  const links = useContext(ForkContext)
  const copies = links?.copies.get(messageId)
  const original = links?.original?.under === messageId ? links.original : null
  if (!copies && !original) return null
  return (
    <>
      {copies ? (
        <div className="flex w-full flex-col items-start gap-0.5">
          <Copies ids={copies} />
        </div>
      ) : null}
      {original ? <ForkedFrom {...original} /> : null}
    </>
  )
}
