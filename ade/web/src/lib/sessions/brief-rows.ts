/**
 * Whose long results the console asks for in brief.
 *
 * A closed row needs an exit code or a count, not 200 kB of output.
 * session-manager can leave the output out and send a brief of it; the row
 * fetches the whole when it is opened. A row takes a brief only when whoever
 * words it says that it reads the same: a worker's renderer with
 * `rowFromBrief`, the console with the list below. Every other result comes
 * whole, as before.
 */

import { getExtRenderers } from '@/lib/ui-slots'
import type { FunctionCallRenderer } from '@/types/injectable-ui'
import type { ResultBrief } from './types'

/** Calls the console words itself; `brief-rows.test.ts` compares the words. */
export const OWN_BRIEF_ROWS: readonly string[] = [
  'coder::read-file',
  'coder::search',
  'coder::tree',
  'coder::list-folder',
]

/**
 * The functions to ask briefs for. One that another renderer words or keeps
 * on show in a closed group stays whole until that one agrees too.
 */
export function briefFunctions(
  renderers: readonly FunctionCallRenderer[] = getExtRenderers().map(
    (entry) => entry.renderer,
  ),
): string[] {
  const names = new Set([...OWN_BRIEF_ROWS, ...renderers.flatMap(namedBy)])
  return [...names].filter(
    (name) =>
      !renderers.some(
        (renderer) => needsWhole(renderer, name) && claims(renderer, name),
      ),
  )
}

/** A worker's own code: it may hand over anything. */
function namedBy({ rowFromBrief }: FunctionCallRenderer): string[] {
  if (!Array.isArray(rowFromBrief)) return []
  return rowFromBrief.filter((name) => typeof name === 'string')
}

function needsWhole(renderer: FunctionCallRenderer, name: string): boolean {
  if (renderer.metadata?.display) return true
  return !!renderer.rowSummary && !namedBy(renderer).includes(name)
}

function claims(renderer: FunctionCallRenderer, functionId: string): boolean {
  try {
    return renderer.isMatch(functionId)
  } catch {
    return true
  }
}

/** A brief as the output it stands for, for what reads a closed row's words. */
export function briefOutput(brief: ResultBrief | undefined): unknown {
  return brief && { content: brief.content, details: brief.details }
}
