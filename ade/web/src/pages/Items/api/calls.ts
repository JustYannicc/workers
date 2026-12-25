import { errorMessage } from '@iii-dev/console-ui/format'
import { fetchFunctionsCatalog } from '@/lib/functions-catalog'
import { getIiiClient } from '@/lib/iii-client'
import type { Problem, ProblemCode } from '../types'

const LIST = '::items::list'

/** The workers that offer lists, by the name in front of `::items::list`. */
export async function findItemWorkers(): Promise<string[]> {
  const functions = await fetchFunctionsCatalog()
  return functions
    .filter(({ id }) => id.endsWith(LIST))
    .map(({ id }) => id.slice(0, -LIST.length))
    .sort()
}

/** The lists of each answer: a worker may leave out one that is empty. */
const LISTS = {
  sources: ['sources'],
  list: ['items', 'problems'],
  read: ['talk', 'unread', 'problems'],
  files: ['files', 'threads', 'problems'],
  file: [],
  choices: ['choices', 'problems'],
}

export async function callWorker<Answer>(
  worker: string,
  name: keyof typeof LISTS,
  input: object = {},
): Promise<Answer> {
  const client = await getIiiClient()
  const answer = await client.call<Answer>(
    `${worker}::items::${name}`,
    input as Record<string, unknown>,
  )
  const empty = Object.fromEntries(LISTS[name].map((list) => [list, []]))
  return { ...empty, ...answer }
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
  'half_done',
  'merge_unknown',
  'offline',
]

const CODE_FIRST = new RegExp(`\\b(${CODES.join('|')}): `)

const codeOf = (error: unknown): string | null => {
  const code = (error as { code?: unknown } | null)?.code
  return typeof code === 'string' ? code : null
}

/**
 * A failed call in the words of an answer's `problems`. Some workers' errors
 * have a code of their own; iii's Node SDK drops it, so there the message
 * begins with it.
 */
export function problemOf(error: unknown): Problem {
  const message = errorMessage(error)
  const named = CODE_FIRST.exec(message)
  const words = named ? message.slice(named.index + named[0].length) : message
  const own = codeOf(error)
  const code =
    CODES.find((name) => name === own) ??
    (named?.[1] as ProblemCode | undefined) ??
    (own === 'TIMEOUT' || /time(d)? ?out/i.test(message)
      ? 'timeout'
      : 'unavailable')
  return { code, message: words }
}
