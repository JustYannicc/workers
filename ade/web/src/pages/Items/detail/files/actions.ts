import type { ItemAction } from '../../types'
import { findAction } from '../allowed-actions'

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
