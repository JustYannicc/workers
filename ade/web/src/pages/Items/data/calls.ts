import { errorMessage } from '@iii-dev/console-ui/format'
import { fetchFunctionsCatalog } from '@/lib/functions-catalog'
import { getIiiClient } from '@/lib/iii-client'
import type { ItemAction, Problem, ProblemCode } from '../types'

const LIST = '::items::list'

/** The workers that offer lists, by the name in front of `::items::list`. */
export async function findItemWorkers(): Promise<string[]> {
  const functions = await fetchFunctionsCatalog()
  return functions
    .filter(({ id }) => id.endsWith(LIST))
    .map(({ id }) => id.slice(0, -LIST.length))
    .sort()
}

export async function callWorker<Answer>(
  worker: string,
  name: 'sources' | 'list' | 'read' | 'files' | 'file' | 'choices',
  input: object = {},
): Promise<Answer> {
  const client = await getIiiClient()
  return client.call<Answer>(
    `${worker}::items::${name}`,
    input as Record<string, unknown>,
  )
}

const CODES: readonly ProblemCode[] = [
  'not_signed_in',
  'forbidden',
  'missing_scope',
  'saml',
  'not_found',
  'rate_limited',
  'unavailable',
  'timeout',
  'unsupported',
  'invalid',
  'head_moved',
  'base_moved',
]

const CODE_FIRST = new RegExp(`\\b(${CODES.join('|')}): `)

/**
 * A failed call in the words of an answer's `problems`. An error on iii
 * carries no fields, so its message begins with the code.
 */
export function problemOf(error: unknown): Problem {
  const message = errorMessage(error)
  const named = CODE_FIRST.exec(message)
  if (named)
    return {
      code: named[1] as ProblemCode,
      message: message.slice(named.index + named[0].length),
    }
  const isLate = /time(d)? ?out/i.test(message)
  return { code: isLate ? 'timeout' : 'unavailable', message }
}

/**
 * Does what an answer's `can` offers. Never repeated by itself: after a
 * failure the caller reads the item again and says what became of it.
 */
export async function runAction<Answer = unknown>(
  { function_id, input }: Pick<ItemAction, 'function_id' | 'input'>,
  extra: Record<string, unknown> = {},
): Promise<Answer> {
  const client = await getIiiClient()
  // The fixed part last: nothing filled in may change what it is about.
  return client.call<Answer>(function_id, { ...extra, ...input })
}
