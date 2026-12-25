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

const linesField = ({ needs }: ItemAction) =>
  needs?.find((need) => need.of === 'line_comments')?.field

function alone(
  { together, action, field }: Way,
  comments: readonly DraftComment[],
  verdicts: readonly Verdict[],
): Step[] {
  if (!together)
    return comments.map((comment) => ({
      action,
      extra: { [field]: comment.on, [textField(action)]: comment.body },
      sent: [comment.id],
    }))
  const only =
    verdicts.find(({ id }) => id === 'comment') ??
    verdicts.find((verdict) => verdict.action.action === action.action)
  return [
    {
      action,
      extra: { ...only?.fixed, [field]: comments.map(plain) },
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
  const field = linesField(action)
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
  const before = way ? alone(way, comments, verdictsOf(can)) : []
  // A plain comment without a word has nothing left to send.
  const last =
    text || action.action === 'approve' ? [{ action, extra, sent: [] }] : []
  return [...before, ...last]
}
