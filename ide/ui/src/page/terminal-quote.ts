import type { Host } from '@iii-dev/console-ui'
import { copyText } from '@iii-dev/console-ui/format'

const MAX_LINES = 400
const MAX_CHARS = 30_000

/** Escape sequences whole, then every control character but tab and line break. */
const ESCAPES = /\x1b(?:\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(?:\x07|\x1b\\)?|[ -/]*[0-~])/g
const CONTROLS = /[\x00-\x08\x0b-\x1f\x7f-\x9f]/g

/**
 * Marked terminal text as it goes into the message box: where it is from, then
 * the lines in a code block. Null when nothing but blanks was marked. It says how
 * much it left out, and carries no line numbers: the terminal drops its oldest
 * lines, so they would soon be wrong.
 */
export function terminalQuote(terminal: string, marked: string): string | null {
  const lines = marked
    .replace(/\r\n?/g, '\n')
    .replace(ESCAPES, '')
    .replace(CONTROLS, '')
    .split('\n')
    .map((line) => line.trimEnd())
  while (lines.length > 0 && lines[0] === '') lines.shift()
  while (lines.at(-1) === '') lines.pop()
  if (lines.length === 0) return null

  const kept: string[] = []
  let room = MAX_CHARS
  for (const line of lines.slice(0, MAX_LINES)) {
    if (line.length > room) {
      // One line without an end is cut in itself, not left out.
      if (kept.length === 0) kept.push(`${line.slice(0, room)}…`)
      break
    }
    kept.push(line)
    room -= line.length + 1
  }
  const left = lines.length - kept.length
  if (left > 0) kept.push(`… ${left.toLocaleString('en-US')} more ${left === 1 ? 'line' : 'lines'}`)

  const text = kept.join('\n')
  const longest = Math.max(0, ...(text.match(/`+/g) ?? []).map((ticks) => ticks.length))
  const fence = '`'.repeat(Math.max(3, longest + 1))
  const name = terminal.replace(CONTROLS, '').replace(/"/g, "'").trim()
  return `From the terminal${name ? ` "${name}"` : ''}:\n\n${fence}\n${text}\n${fence}\n`
}

/** Where the text went: into the message box, or only onto the clipboard. */
export type QuoteDelivery = 'composed' | 'copied' | 'lost'

/**
 * Puts text into the message box of the terminal's own chat, for the person to go
 * on writing; it is never sent. Where that chat is not open on this page, or no
 * chat can be told apart, it is copied instead.
 */
export async function addToChat(host: Host, chat: string | null, text: string): Promise<QuoteDelivery> {
  const result = host.chat?.compose?.(chat === null ? { text, ifUnambiguous: true } : { text, sessionId: chat })
  // Consoles from before the answer return nothing: they have taken it.
  if (host.chat?.compose && result !== 'unavailable' && result !== 'ambiguous') return 'composed'
  return (await copyText(text)) ? 'copied' : 'lost'
}
