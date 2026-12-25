import { gotNoAnswer, problemOf, runAction } from '../../api/calls'
import type { ItemAction, LineComment } from '../../types'
import { findAction } from '../allowed-actions'
import type { DraftComment } from './review-drafts'

/** The field that takes what the person wrote. */
export function textField({ needs }: ItemAction): string {
  const texts = needs?.filter(
    ({ of, values }) => !values && (of ?? 'text') === 'text',
  )
  return (
    (texts?.find(({ required }) => required) ?? texts?.[0])?.field ?? 'body'
  )
}

/** How comments on lines reach the service. */
export type Way =
  | { together: true; action: ItemAction; field: string }
  | { together: false; action: ItemAction; field: string }

/** All in one review where the service can; one after the other elsewhere. */
export function wayToComment(can: readonly ItemAction[]): Way | null {
  for (const [name, of, together] of [
    ['review', 'line_comments', true],
    ['comment', 'line', false],
  ] as const) {
    const action = findAction(can, name)
    const field = action?.needs?.find((need) => need.of === of)?.field
    if (action && field) return { together, action, field }
  }
  return null
}

/**
 * Sends the comments and tells `sent` which ones arrived, as they do. Stops at
 * the first that fails: the rest stays where it is.
 */
export async function sendComments(
  { together, action, field }: Way,
  comments: readonly DraftComment[],
  extra: Record<string, unknown>,
  sent: (ids: string[]) => void,
): Promise<void> {
  if (together) {
    const all: LineComment[] = comments.map(({ on, body }) => ({ on, body }))
    await runAction(action, { ...extra, [field]: all })
    sent(comments.map(({ id }) => id))
    return
  }
  for (const { id, on, body } of comments) {
    await runAction(action, { [field]: on, [textField(action)]: body })
    sent([id])
  }
}

/** Said where a button is grey because another write is under way. */
export const STILL_SENDING = 'Something is still being sent.'

/** Nothing was sent, and the message says why. */
export class NotSent extends Error {}

/** What went wrong with a write. Without an answer nobody knows if it did. */
export function failureOf(error: unknown): string {
  if (error instanceof NotSent) return error.message
  const { code, message } = problemOf(error)
  if (gotNoAnswer(error))
    return `No clear answer came, so it may have arrived. Look before you send it again. (${message})`
  if (code === 'head_moved' || code === 'base_moved')
    return 'The code has moved on since it was read, so nothing was sent.'
  return message
}
