import { errorMessage } from '@iii-dev/console-ui/format'
import { isFunctionNotFound } from '@/lib/errors'
import { fetchFunctionsCatalog } from '@/lib/functions-catalog'
import { getIiiClient } from '@/lib/iii-client'
import type { ItemAction, Problem, ProblemCode } from '../types'

const LIST = '::items::list'

/** The workers that offer lists, by the name in front of `::items::list`. */
export async function findItemWorkers(): Promise<string[]> {
  const functions = await fetchFunctionsCatalog({ fresh: true })
  return functions
    .filter(({ id }) => id.endsWith(LIST))
    .map(({ id }) => id.slice(0, -LIST.length))
    .sort()
}

/** The lists of each answer: a worker may leave out one that is empty. */
const LISTS = {
  sources: ['sources'],
  list: ['items', 'problems'],
  read: ['talk', 'can', 'unread', 'problems'],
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
  'changed',
]

/** At the start or behind the engine's own words: "has changed: …" is none. */
const CODE_FIRST = new RegExp(`(?:^|: )(${CODES.join('|')}): `)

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
  // Some say it twice: `errorMessage` puts an error's code first as well.
  const words = named
    ? message
        .slice(named.index + named[0].length)
        .replace(new RegExp(`^(?:${named[1]}: )+`), '')
    : message
  const own = codeOf(error)
  if (isFunctionNotFound(error))
    return {
      code: 'unavailable',
      message: 'Its worker isn’t running at the moment.',
    }
  const code =
    CODES.find((name) => name === own) ??
    (named?.[1] as ProblemCode | undefined) ??
    (own === 'TIMEOUT' || /time(d)? ?out/i.test(message)
      ? 'timeout'
      : 'unavailable')
  return { code, message: words }
}

/** The last two are the engine's, when the worker went away in the middle. */
const LOST = new Set([
  'unavailable',
  'STREAM_CLOSED',
  'invocation_stopped',
  'invocation_error',
])

/**
 * No answer came back, or the worker got none itself: a write may have been
 * done all the same. Any other code is a refusal, also one not known here.
 */
export function gotNoAnswer(error: unknown): boolean {
  const message = errorMessage(error)
  // `offline`: no connection was made, so nothing was sent.
  const { code } = problemOf(error)
  if (code === 'timeout') return true
  if (code !== 'unavailable') return false
  // The worker's own word for it, whatever code the engine gave the failure.
  if (CODE_FIRST.exec(message)?.[1] === 'unavailable') return true
  const own = codeOf(error)
  return own === null || LOST.has(own)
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
