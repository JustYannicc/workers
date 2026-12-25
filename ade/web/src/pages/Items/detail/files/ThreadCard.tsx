// From T3 Code (MIT), see ade/NOTICE.
import { Circle, CircleCheck } from '@iii-workers/icons'
import { useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { Pressable } from '@/components/ui/Pressable'
import { Markdown } from '@/lib/markdown'
import { Age, PersonLabel } from '../../list/presentation'
import type { ItemText, Talk, TalkReply } from '../../types'
import { findAction } from '../allowed-actions'
import { clearDraft, useDraft } from '../drafts'
import { failureOf, textField } from './actions'
import { CommentForm } from './CommentForm'
import { useCode } from './code-context'
import { OpenThere } from './OpenThere'

export const CARD =
  'mx-3 my-2 rounded-lg border border-border bg-panel p-3 text-body text-ink'

/** One conversation: under its line, or in the list of those without one. */
export function ThreadCard({ thread }: { thread: Talk }) {
  const { act, drafts } = useCode()
  const [written, setWritten] = useDraft(drafts, thread.id)
  const [open, setOpen] = useState(!thread.resolved)
  const [writing, setWriting] = useState(written !== '')
  const [busy, setBusy] = useState(false)
  const [failed, setFailed] = useState<string | null>(null)
  const reply = findAction(thread.can, 'comment')
  const resolve = findAction(thread.can, 'resolve')
  const said: TalkReply[] = [thread, ...(thread.replies ?? [])]
  const missing = thread.more ?? 0
  const count = said.length + missing

  /** Whether it was done. A failure stays in sight, and so does the text. */
  const doIt = async (...args: Parameters<typeof act>) => {
    setFailed(null)
    setBusy(true)
    try {
      return await act(...args)
    } catch (error) {
      setFailed(failureOf(error))
      return false
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className={CARD}>
      <div className="flex flex-wrap items-center gap-2 text-xs text-ink-faint">
        {thread.resolved ? (
          <CircleCheck aria-hidden className="size-4 text-ok" />
        ) : (
          <Circle aria-hidden className="size-4" />
        )}
        <Pressable
          className="rounded-sm hover:text-ink"
          aria-expanded={open}
          onClick={() => setOpen(!open)}
        >
          {thread.resolved ? 'Resolved' : 'Open'} · {count}{' '}
          {count === 1 ? 'comment' : 'comments'}
        </Pressable>
        {thread.on?.outdated ? <span>Outdated</span> : null}
        {resolve ? (
          <Button
            size="xs"
            variant="ghost"
            className="ml-auto"
            disabled={busy || !!resolve.blocked}
            title={resolve.blocked?.why}
            onClick={() =>
              void doIt(
                resolve,
                {},
                thread.resolved
                  ? 'Open this conversation again?'
                  : 'Resolve this conversation?',
              )
            }
          >
            {thread.resolved ? 'Open again' : 'Resolve'}
          </Button>
        ) : null}
      </div>
      {open ? (
        <div className="mt-2 flex flex-col gap-3">
          {said.map((one) => (
            <article key={one.id} className="min-w-0">
              <div className="flex items-center gap-2 text-xs text-ink-faint">
                <PersonLabel person={one.who} />
                <Age at={one.at} />
              </div>
              <Said {...one} />
            </article>
          ))}
          {missing > 0 ? (
            <p className="text-xs text-ink-faint">
              {missing} more {missing === 1 ? 'answer' : 'answers'} not loaded.{' '}
              <OpenThere />
            </p>
          ) : null}
        </div>
      ) : null}
      {failed ? (
        <p role="alert" className="mt-2 text-xs text-alert">
          {failed}
        </p>
      ) : null}
      {open && reply ? (
        <div className="mt-2">
          {writing ? (
            <CommentForm
              label="Answer to this conversation"
              submit="Answer"
              text={written}
              onText={setWritten}
              onCancel={() => setWriting(false)}
              onSubmit={async () => {
                const extra = { [textField(reply)]: written.trim() }
                if (!(await doIt(reply, extra, 'Post this answer?'))) return
                clearDraft(drafts, thread.id, written)
                setWriting(false)
              }}
            />
          ) : (
            <Button
              size="xs"
              variant="ghost"
              disabled={!!reply.blocked}
              title={reply.blocked?.why}
              onClick={() => setWriting(true)}
            >
              {written ? 'Go on with your answer' : 'Answer'}
            </Button>
          )}
        </div>
      ) : null}
    </div>
  )
}

function Said({ body, hidden }: Pick<TalkReply, 'body' | 'hidden'>) {
  if (hidden)
    return <p className="mt-1 text-xs text-ink-faint">Hidden: {hidden}</p>
  return body ? <Words {...body} /> : null
}

function Words({ markup, value, cut }: ItemText) {
  return (
    <div className="chat-prose [&_p:first-child]:mt-0! [&_p:last-child]:mb-0! mt-1 min-w-0 text-body">
      {markup === 'markdown' ? (
        <Markdown>{value}</Markdown>
      ) : (
        <p className="whitespace-pre-wrap">{value}</p>
      )}
      {cut ? (
        <p className="text-xs text-ink-faint">The rest is on the service.</p>
      ) : null}
    </div>
  )
}
