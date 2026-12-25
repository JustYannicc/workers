// From T3 Code (MIT), see ade/NOTICE.
import { ChevronDown, ChevronUp } from '@iii-workers/icons'
import { useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { Textarea } from '@/components/shadcn/textarea'
import { SegmentedControl } from '@/components/ui/ModeToggle'
import { clearDraft, REVIEW, useDraft } from '../drafts'
import { useWrites } from '../writes'
import {
  failureOf,
  NotSent,
  STILL_SENDING,
  sendComments,
  textField,
  type Way,
} from './actions'
import { useCode } from './code-context'
import { DraftCard, Writing } from './LineNotes'
import { ReasonButton } from './ReasonButton'
import {
  type DraftComment,
  dropComments,
  forDiff,
  readDrafts,
  useDrafts,
} from './review-drafts'

const comments = (count: number) =>
  `${count} ${count === 1 ? 'comment' : 'comments'}`

/**
 * The comments that wait, below the code: all of them, also those whose lines
 * a push has taken away. Nothing is sent before somebody presses "Send".
 */
export function ReviewBar({
  way,
  writingIsLost,
}: {
  way: Way | null
  /** The comment being written has no line in this diff. */
  writingIsLost: boolean
}) {
  const { act, drafts: key, read } = useCode()
  const { comments: waiting } = useDrafts(key)
  const { ready, old } = forDiff(waiting, read)
  const [open, setOpen] = useState(false)
  // Said here, since the bar may have nothing left to show but this.
  const [said, setSaid] = useState<{ failed: boolean; text: string } | null>(
    null,
  )
  const [sending, setSending] = useState(false)

  const send = async (way: Way, choice: Record<string, unknown>) => {
    const { action, together } = way
    let left: DraftComment[] = []
    let arrived = 0
    const work = async () => {
      setSending(true)
      // Afresh: another window may have sent some of them since.
      const now = readDrafts(key)
      left = forDiff(now.comments, read).ready.filter(({ id }) =>
        ready.some((one) => one.id === id),
      )
      if (left.length === 0)
        throw new NotSent(
          'These were sent or discarded in another window. Nothing was sent.',
        )
      const summary = together ? (now.answers[REVIEW] ?? '') : ''
      const words = summary.trim()
      await sendComments(
        way,
        left,
        { ...choice, ...(words ? { [textField(action)]: words } : {}) },
        (ids) => {
          arrived += ids.length
          dropComments(key, ids)
        },
      )
      clearDraft(key, REVIEW, summary)
    }
    setSaid(null)
    try {
      if (!(await act(action, `Send ${comments(ready.length)}?`, work))) return
      setSaid({ failed: false, text: `${comments(arrived)} sent.` })
      setOpen(false)
    } catch (error) {
      const part =
        arrived > 0
          ? `${arrived} of ${left.length} were sent, the others are still here. `
          : ''
      setSaid({ failed: true, text: part + failureOf(error) })
    } finally {
      setSending(false)
    }
  }

  if (waiting.length === 0 && !writingIsLost && !said) return null
  return (
    <section
      aria-label="Your review"
      className="flex max-h-3/5 shrink-0 flex-col border-t border-border bg-panel text-body"
    >
      <div className="flex min-h-10 flex-wrap items-center gap-2 px-3 py-1.5">
        {waiting.length > 0 ? (
          <span>{comments(waiting.length)} not sent</span>
        ) : null}
        {said ? (
          <span
            role={said.failed ? 'alert' : 'status'}
            className={said.failed ? 'text-alert' : 'text-ink-faint'}
          >
            {said.text}
          </span>
        ) : null}
        {waiting.length > 0 ? (
          <Button
            size="sm"
            variant="secondary"
            className="ml-auto"
            aria-expanded={open}
            onClick={() => setOpen(!open)}
          >
            Finish review
            {open ? <ChevronDown /> : <ChevronUp />}
          </Button>
        ) : null}
      </div>
      {writingIsLost ? <Writing /> : null}
      {open && waiting.length > 0 ? (
        <div className="min-h-0 overflow-y-auto pb-3">
          {waiting.map((draft) => (
            <DraftCard key={draft.id} draft={draft} showPlace />
          ))}
          {old.length > 0 ? (
            <p className="px-3 pb-2 text-xs text-warn">
              {comments(old.length)} written on an earlier commit{' '}
              {old.length === 1 ? 'is' : 'are'} left out.
            </p>
          ) : null}
          {way === null ? (
            <p className="px-3 text-xs text-ink-faint">
              Comments on lines can’t be sent right now. They stay here.
            </p>
          ) : ready.length > 0 ? (
            <SendForm
              way={way}
              count={ready.length}
              sending={sending}
              onSend={(choice) => void send(way, choice)}
            />
          ) : null}
        </div>
      ) : null}
    </section>
  )
}

function SendForm({
  way: { action, together },
  count,
  sending,
  onSend,
}: {
  way: Way
  count: number
  sending: boolean
  onSend: (choice: Record<string, unknown>) => void
}) {
  const { drafts } = useCode()
  const [text, setText] = useDraft(drafts, REVIEW)
  const { busy } = useWrites(drafts)
  // Such as whether the review only comments or asks for changes.
  const choice = together
    ? action.needs?.find(({ values }) => values?.length)
    : undefined
  const values = choice?.values ?? []
  const [picked, setPicked] = useState(values[0])
  const why =
    action.blocked?.why ?? (busy && !sending ? STILL_SENDING : undefined)
  return (
    <div className="flex flex-col gap-2 px-3">
      {together ? (
        <Textarea
          value={text}
          aria-label="Summary of the review"
          placeholder="Summary, if you like"
          dir="auto"
          onChange={(event) => setText(event.currentTarget.value)}
        />
      ) : null}
      {choice && values.length > 1 ? (
        <SegmentedControl
          variant="radio"
          aria-label={choice.name}
          value={picked}
          onChange={setPicked}
          options={values.map((value) => ({
            value,
            label:
              action.choices?.find(({ id }) => id === value)?.name ?? value,
          }))}
        />
      ) : null}
      <div className="flex flex-wrap items-center justify-end gap-2">
        {why ? (
          <span aria-hidden className="text-xs text-ink-faint">
            {why}
          </span>
        ) : null}
        <ReasonButton
          size="sm"
          disabled={sending}
          why={why}
          onClick={() => onSend(choice ? { [choice.field]: picked } : {})}
        >
          {sending ? 'Sending…' : `Send ${comments(count)}`}
        </ReasonButton>
      </div>
    </div>
  )
}
