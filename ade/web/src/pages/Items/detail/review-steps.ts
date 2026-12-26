import type { ItemAction, LineComment } from '../types'
import { findAction } from './allowed-actions'
import { textField, type Way, wayToComment } from './files/actions'
import type { DraftComment } from './files/review-drafts'

export interface Verdict {
  id: string
  name: string
  action: ItemAction
  /** It can't be sent without words of its own. */
  needsText: boolean
  /** The verdict as a field of the action. */
  fixed: Record<string, unknown>
}

const needsText = ({ needs }: ItemAction) =>
  !!needs?.some(
    ({ of, values, required }) =>
      required && !values && (of ?? 'text') === 'text',
  )

/** What a review can come to: the choices of `review`, and `approve`. */
export function verdictsOf(can: readonly ItemAction[]): Verdict[] {
  const review = findAction(can, 'review')
  const approve = findAction(can, 'approve')
  const field = review?.needs?.find(({ values }) => !!values)?.field
  return [
    ...(review?.choices ?? []).map(({ id, name, needs }) => {
      const action = {
        ...(review as ItemAction),
        needs: [...(review?.needs ?? []), ...(needs ?? [])],
      }
      return {
        id,
        name,
        action,
        needsText: needsText(action),
        fixed: field ? { [field]: id } : {},
      }
    }),
    ...(approve
      ? [
          {
            id: 'approve',
            name: 'Approve',
            action: approve,
            needsText: needsText(approve),
            fixed: {},
          },
        ]
      : []),
  ]
}

export interface Step {
  action: ItemAction
  extra: Record<string, unknown>
  /** The comments on lines that went with it. */
  sent: string[]
}

const plain = ({ on, body }: DraftComment): LineComment => ({ on, body })

/** The field for several comments on lines. */
export const lineField = ({ needs }: ItemAction) =>
  needs?.find((need) => need.of === 'line_comments')?.field

/** The comments on lines, with a summary where the service takes both. */
export function commentSteps(
  { together, action, field }: Way,
  comments: readonly DraftComment[],
  /** The verdict and the summary, for a service that takes all at once. */
  along: Record<string, unknown> = {},
): Step[] {
  if (comments.length === 0) return []
  if (!together)
    return comments.map((comment) => ({
      action,
      extra: { [field]: comment.on, [textField(action)]: comment.body },
      sent: [comment.id],
    }))
  return [
    {
      action,
      extra: { ...along, [field]: comments.map(plain) },
      sent: comments.map(({ id }) => id),
    },
  ]
}

/**
 * The calls for a review: one where the service takes everything together,
 * else the comments on lines first and the verdict last.
 */
export function reviewSteps(
  can: readonly ItemAction[],
  { action, fixed }: Verdict,
  text: string,
  comments: readonly DraftComment[],
): Step[] {
  const extra = { ...fixed, ...(text ? { [textField(action)]: text } : {}) }
  const field = lineField(action)
  if (comments.length === 0) return [{ action, extra, sent: [] }]
  if (field)
    return [
      {
        action,
        extra: { ...extra, [field]: comments.map(plain) },
        sent: comments.map(({ id }) => id),
      },
    ]
  const way = wayToComment(can)
  const verdicts = verdictsOf(can)
  const only =
    verdicts.find(({ id }) => id === 'comment') ??
    verdicts.find(({ action: one }) => one.action === way?.action.action)
  const before = way ? commentSteps(way, comments, only?.fixed) : []
  // A plain comment without a word has nothing left to send.
  const last =
    text || action.action === 'approve' ? [{ action, extra, sent: [] }] : []
  return [...before, ...last]
}
