import type { ApprovalNote } from '@/types/chat'

/** The approval note of a result entry; anything else there reads as none. */
export function approvalNote(
  origin: Record<string, unknown> | undefined,
): ApprovalNote | undefined {
  const note = origin?.approval as
    | { decision?: unknown; by?: unknown }
    | undefined
  if (note?.decision !== 'allow' && note?.decision !== 'deny') return undefined
  return {
    decision: note.decision,
    ...(typeof note.by === 'string' && note.by ? { by: note.by } : {}),
  }
}

/** Where the known connections sit. A browser's name is `browser:` and
 * random letters. */
const WAYS: ReadonlyArray<readonly [name: RegExp, words: string]> = [
  [/^browser:/, 'in the browser'],
  [/^iii-cli:/, 'from a terminal'],
  [/^harness-tui(-|$)/, 'in the terminal client'],
  [/^telegram-bot$/, 'on Telegram'],
  [/^slack$/, 'on Slack'],
]

/**
 * "Allowed in the browser", "Denied from a terminal", from the name the
 * decision came in by. An unknown name is set off from the text around it, so
 * it can't turn its direction.
 */
export function approvalText({ decision, by }: ApprovalNote): string {
  const verb = decision === 'allow' ? 'Allowed' : 'Denied'
  if (!by) return verb
  const way = WAYS.find(([name]) => name.test(by))
  return `${verb} ${way ? way[1] : `through \u2068${by}\u2069`}`
}
