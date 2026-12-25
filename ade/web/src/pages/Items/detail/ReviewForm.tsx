// From T3 Code (MIT), see ade/NOTICE.
import { useQueryClient } from '@tanstack/react-query'
import { type RefObject, useId, useState } from 'react'
import { Button } from '@/components/shadcn/button'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/shadcn/select'
import { Textarea } from '@/components/shadcn/textarea'
import { threadsKey } from '../api/queries'
import type { FilesAnswer } from '../types'
import { clearDraft, REVIEW, useDraft } from './drafts'
import {
  type DraftComment,
  dropComments,
  forDiff,
  readDrafts,
  useDrafts,
} from './files/review-drafts'
import { useItemActions } from './item-actions'
import { reviewSteps, verdictsOf } from './review-steps'

/** A review of the commit on the screen, with the comments on its lines. */
export function ReviewForm({
  textarea,
  onSent,
}: {
  textarea: RefObject<HTMLTextAreaElement | null>
  onSent: () => void
}) {
  const { worker, answer, drafts, busy, run, ask } = useItemActions()
  const [text, setText] = useDraft(drafts, REVIEW)
  const { comments: all } = useDrafts(drafts)
  const queries = useQueryClient()
  const head = answer.item.branch?.head_sha ?? ''
  /** Those that can still go to their lines in the code as it is loaded. */
  const placed = (waiting: readonly DraftComment[]) =>
    forDiff(waiting, {
      head_sha: head,
      version: queries.getQueryData<FilesAnswer>(
        threadsKey(worker, answer.item.id, head),
      )?.version,
    })
  const { ready: comments, old } = placed(all)
  const verdicts = verdictsOf(answer.can)
  const [picked, setPicked] = useState(verdicts[0]?.id)
  const label = useId()
  const verdict = verdicts.find(({ id }) => id === picked) ?? verdicts[0]
  if (!verdict) return null
  const why = verdict.action.blocked?.why
  const words = text.trim()
  const ready =
    !busy &&
    !why &&
    (!!words ||
      (!verdict.needsText && (verdict.id === 'approve' || comments.length > 0)))

  const submit = async () => {
    if (!ready) return
    const steps = reviewSteps(answer.can, verdict, words, comments)
    for (const step of steps) {
      const { action, extra, sent } = step
      if (action.asks) {
        ask({
          action,
          filled: extra,
          onDone: () => {
            dropComments(drafts, sent)
            clearDraft(drafts, REVIEW, text)
          },
        })
        return onSent()
      }
      const still = () => {
        const { ready: waiting } = placed(readDrafts(drafts).comments)
        const mine = waiting.filter(({ id }) => sent.includes(id))
        if (mine.length === sent.length) return extra
        const isEmpty =
          mine.length === 0 &&
          (step !== steps.at(-1) || (!words && verdict.id !== 'approve'))
        if (isEmpty) return null
        return reviewSteps(answer.can, verdict, words, mine)[0].extra
      }
      const { became } = await run(action, still, undefined, () => {
        dropComments(drafts, sent)
        if (step === steps.at(-1)) clearDraft(drafts, REVIEW, text)
      })
      if (became !== 'done') return
    }
    onSent()
  }
  const items = verdicts.map(({ id, name }) => ({ value: id, label: name }))
  return (
    <form
      className="space-y-2"
      onSubmit={(event) => {
        event.preventDefault()
        void submit()
      }}
    >
      <Textarea
        ref={textarea}
        dir="auto"
        aria-label="Summary of the review"
        placeholder={why ?? 'Summarize your review'}
        className="max-h-64"
        disabled={!!busy || !!why}
        value={text}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== 'Enter' || !(event.metaKey || event.ctrlKey)) return
          event.preventDefault()
          if (!event.repeat) void submit()
        }}
      />
      <p className="text-xs text-ink-faint">
        {comments.length > 0
          ? `With ${comments.length === 1 ? '1 comment' : `${comments.length} comments`} on lines. `
          : null}
        {old.length > 0
          ? `${old.length === 1 ? '1 was' : `${old.length} were`} written on an earlier commit and stay${old.length === 1 ? 's' : ''} in the code tab. `
          : null}
        It is for commit <code>{answer.item.branch?.head_sha.slice(0, 7)}</code>
        .
      </p>
      {why ? <p className="text-xs text-warn-strong">{why}</p> : null}
      <div className="flex flex-wrap items-center justify-end gap-2">
        {verdicts.length > 1 ? (
          <>
            <span id={label} className="sr-only">
              What the review comes to
            </span>
            <Select
              items={items}
              value={verdict.id}
              disabled={!!busy}
              onValueChange={(next) => {
                if (next) setPicked(next)
              }}
            >
              <SelectTrigger size="sm" aria-labelledby={label}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {items.map((item) => (
                  <SelectItem key={item.value} value={item.value}>
                    {item.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </>
        ) : null}
        <Button type="submit" size="sm" disabled={!ready}>
          {busy
            ? 'Sending…'
            : verdicts.length > 1
              ? 'Submit review'
              : verdict.name}
        </Button>
      </div>
    </form>
  )
}
