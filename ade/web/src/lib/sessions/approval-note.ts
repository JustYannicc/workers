import type { ApprovalNote } from '@/types/chat'

/** The approval note of a result entry; anything else there reads as none. */
export function approvalNote(
  origin: Record<string, unknown> | undefined,
): ApprovalNote | undefined {
  const note = origin?.approval as
    | { decision?: unknown; by?: unknown }
    | undefined
  if (note?.decision !== 'allow' && note?.decision !== 'deny') {
    const allowedBy = origin?.allowed_by
    return typeof allowedBy === 'string' && allowedBy
      ? { decision: 'allow', allowedBy }
      : undefined
  }
  return {
    decision: note.decision,
    ...(typeof note.by === 'string' && note.by ? { by: note.by } : {}),
  }
}

/**
 * The function that answered an MCP server's form in the person's place. Only
 * mcp-client says it, in the result of a server's tool: whatever another
 * function returns under that name is its own data.
 */
export function formAnsweredBy(
  functionId: string,
  output: unknown,
): string | undefined {
  if (!functionId.startsWith('mcp::')) return undefined
  const { details } = (output ?? {}) as {
    details?: { answered_by?: unknown } | null
  }
  const by = details?.answered_by
  return typeof by === 'string' && by ? by : undefined
}

/** "Form answered by policy::mail". */
export function formAnsweredText(by: string): string {
  return `Form answered by ${setOff(by)}`
}

/** The connections iii's own surfaces answer by, in words. A browser's name is
 * `browser:` and random letters. */
const WAYS: ReadonlyArray<readonly [name: RegExp, words: string]> = [
  [/^browser:/, 'browser'],
  [/^iii-cli:/, 'terminal'],
  [/^harness-tui(-|$)/, 'terminal client'],
  [/^telegram-bot$/, 'Telegram'],
  [/^slack$/, 'Slack'],
]

/** A name from elsewhere, set off from the text around it and without the
 * characters that could turn it. */
function setOff(name: string): string {
  return `\u2068${name.replace(/\p{C}/gu, '')}\u2069`
}

/**
 * "Allowed, answered from: browser". A connection names itself, so this says
 * where the answer came from by that name, never who gave it. An unknown name is
 * set off from the text around it and loses its control and format characters,
 * so it can't turn that text's direction.
 */
export function approvalText({
  decision,
  by,
  allowedBy,
}: ApprovalNote): string {
  if (allowedBy) return `Allowed by ${setOff(allowedBy)}`
  const verb = decision === 'allow' ? 'Allowed' : 'Denied'
  if (!by) return verb
  const way = WAYS.find(([name]) => name.test(by))
  return `${verb}, answered from: ${way ? way[1] : setOff(by)}`
}
