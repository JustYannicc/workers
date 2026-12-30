import { readListedFunctions } from '@/lib/engine-functions'
import type { FunctionEntry } from '@/lib/functions'

/** The gate's reading of the mark: a missing, null or false one is none, and
 *  one it doesn't know counts as `each_time`. */
function markOf(metadata: unknown): FunctionEntry['needsHuman'] {
  if (!metadata || typeof metadata !== 'object') return undefined
  const mark = (metadata as Record<string, unknown>).needs_human
  if (mark === undefined || mark === null || mark === false) return undefined
  return mark === true ? true : 'each_time'
}

function parseFunctionsCatalogResponse(res: unknown): FunctionEntry[] {
  if (!res || typeof res !== 'object') return []
  const rows = (res as Record<string, unknown>).functions
  if (!Array.isArray(rows)) return []

  const out: FunctionEntry[] = []
  for (const raw of rows) {
    if (!raw || typeof raw !== 'object') continue
    const o = raw as Record<string, unknown>
    const id = typeof o.function_id === 'string' ? o.function_id : ''
    const description = typeof o.description === 'string' ? o.description : ''
    if (!id) continue
    const needsHuman = markOf(o.metadata)
    const metadata = o.metadata as { title?: unknown } | null | undefined
    const title =
      typeof metadata?.title === 'string' ? metadata.title.trim() : ''
    out.push({
      id,
      description,
      ...(title ? { title } : {}),
      ...(needsHuman ? { needsHuman } : {}),
    })
  }
  return out
}

/** The functions the engine lists by default (no internal ones). */
export async function fetchFunctionsCatalog(): Promise<FunctionEntry[]> {
  return parseFunctionsCatalogResponse(await readListedFunctions())
}
