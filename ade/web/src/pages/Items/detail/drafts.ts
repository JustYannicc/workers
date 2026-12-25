import type { ItemAction } from '../types'
import {
  changeDrafts,
  readDrafts,
  setAnswer,
  useDrafts,
} from './files/review-drafts'
import { saidWith } from './outcome'

/** Comments, reviews and answers that were begun, one store with the code's. */
export const COMMENT = ':comment'
export const REVIEW = ':review'

/** `name` is one of those above, or the id of a thread. */
export function useDraft(
  key: string,
  name: string,
): [string, (text: string) => void] {
  const text = useDrafts(key).answers[name] ?? ''
  return [text, (next) => setAnswer(key, name, next)]
}

/** Only what was sent goes: something written meanwhile stays. */
export function clearDraft(key: string, name: string, sent: string): void {
  if (readDrafts(key).answers[name] !== sent) return
  changeDrafts(key, (drafts) => {
    const { [name]: _, ...answers } = drafts.answers
    return { ...drafts, answers }
  })
}

interface Sent {
  action: ItemAction
  extra: Record<string, unknown>
  about?: string
}

const draftOf = ({ action: { action }, about }: Sent) =>
  about ?? (action === 'review' || action === 'approve' ? REVIEW : COMMENT)

/** Takes the words of a write out of the drafts, once they are there. */
export function dropSent(key: string, sent: Sent): void {
  const name = draftOf(sent)
  changeDrafts(key, (drafts) => {
    let { answers, comments } = drafts
    for (const { body, on } of saidWith(sent.action, sent.extra)) {
      if (!on && answers[name]?.trim() === body) {
        const { [name]: _, ...rest } = answers
        answers = rest
      }
      const at = comments.findIndex(
        (one) =>
          one.body.trim() === body &&
          JSON.stringify(one.on) === JSON.stringify(on),
      )
      if (on && at >= 0) comments = comments.filter((_, index) => index !== at)
    }
    return { ...drafts, answers, comments }
  })
}

/**
 * Puts words that were written in a dialog into their box, before the dialog
 * goes. `filled`: what it began with, which came from there.
 */
export function keepWords(key: string, sent: Sent, filled: Sent['extra']) {
  const own = (extra: Sent['extra']) =>
    saidWith(sent.action, extra).find(({ on }) => !on)?.body ?? ''
  const body = own(sent.extra)
  // Unchanged, it is still in its box, or has been sent from there.
  if (!body || body === own(filled)) return
  const name = draftOf(sent)
  const there = readDrafts(key).answers[name]?.trim() ?? ''
  if (there === body) return
  const isOther = there && there !== own(filled)
  setAnswer(key, name, isOther ? `${there}\n\n${body}` : body)
}
