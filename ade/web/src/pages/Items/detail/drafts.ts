import {
  changeDrafts,
  readDrafts,
  setAnswer,
  useDrafts,
} from './files/review-drafts'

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
