// From T3 Code (MIT), see ade/NOTICE.
import { ChevronDown, ChevronUp } from '@iii-workers/icons'
import { useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { Textarea } from '@/components/shadcn/textarea'
import { SegmentedControl } from '@/components/ui/ModeToggle'
import type { ItemAction } from '../../types'
import { clearDraft, REVIEW, useDraft } from '../drafts'
import { failureOf, sendComments, textField, type Way } from './actions'
import { useCode } from './code-context'
import { DraftCard, Writing } from './LineNotes'
import {
  type DraftComment,
  dropComments,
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
  ask,
  readAgain,
  writingIsLost,
}: {
  way: Way | null
  ask: (action: ItemAction, title: string) => Promise<boolean>
  readAgain: () => void
  /** The comment being written has no line in this diff. */
  writingIsLost: boolean
}) {
  const { drafts: key } = useCode()
  const { comments: waiting } = useDrafts(key)
  const [open, setOpen] = useState(false)
  // Said here, since the bar may have nothing left to show but this.
  const [said, setSaid] = useState<{ failed: boolean; text: string } | null>(
    null,
  )
  const [sending, setSending] = useState(false)

  const send = async (
    { action, ...rest }: Way,
    list: readonly DraftComment[],
    extra: Record<string, unknown>,
  ) => {
    if (!(await ask(action, `Send ${comments(list.length)}?`))) return
    let arrived = 0
    setSending(true)
    setSaid(null)
    try {
      await sendComments({ action, ...rest }, list, extra, (ids) => {
        arrived += ids.length
        dropComments(key, ids)
      })
      const summary = readDrafts(key).answers[REVIEW]
      if (rest.together && summary) clearDraft(key, REVIEW, summary)
      setSaid({ failed: false, text: `${comments(arrived)} sent.` })
      setOpen(false)
    } catch (error) {
      const part =
        arrived > 0
          ? `${arrived} of ${list.length} were sent, the others are still here. `
          : ''
      setSaid({ failed: true, text: part + failureOf(error) })
    } finally {
      setSending(false)
      readAgain()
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
          {way ? (
            <SendForm
              way={way}
              count={waiting.length}
              sending={sending}
              onSend={(extra) => void send(way, waiting, extra)}
            />
          ) : (
            <p className="px-3 text-xs text-ink-faint">
              Comments on lines can’t be sent right now. They stay here.
            </p>
          )}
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
  onSend: (extra: Record<string, unknown>) => void
}) {
  const [text, setText] = useDraft(useCode().drafts, REVIEW)
  // Such as whether the review only comments or asks for changes.
  const choice = together
    ? action.needs?.find(({ values }) => values?.length)
    : undefined
  const values = choice?.values ?? []
  const [picked, setPicked] = useState(values[0])
  const why = action.blocked?.why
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
        {why ? <span className="text-xs text-ink-faint">{why}</span> : null}
        <Button
          size="sm"
          disabled={sending || !!why}
          onClick={() =>
            onSend({
              ...(choice ? { [choice.field]: picked } : {}),
              ...(text.trim() ? { [textField(action)]: text.trim() } : {}),
            })
          }
        >
          {sending ? 'Sending…' : `Send ${comments(count)}`}
        </Button>
      </div>
    </div>
  )
}
