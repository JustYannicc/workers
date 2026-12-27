import { errorMessage } from '@iii-dev/console-ui/format'
import { isFunctionNotFound } from '@/lib/errors'
import type { Problem, ProblemCode } from '../types'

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
  'unclear',
]

/** At the start or behind the engine's own words: "has changed: …" is none. */
const CODE_FIRST = new RegExp(`(?:^|: )(${CODES.join('|')}): `)

/** Said when the worker went away in the middle, or was never heard. */
const LOST = [
  'unavailable',
  'STREAM_CLOSED',
  'invocation_stopped',
  'invocation_error',
  'interrupted',
]
const LOST_FIRST = new RegExp(`^(${LOST.join('|')}): `)

/** The engine's own words for "it failed", which say nothing more. */
const ENGINE_FIRST = /^(?:(?:invocation_failed|handler error): )+/

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value)
const isText = (value: unknown): value is string =>
  typeof value === 'string' && value !== ''

interface Failure {
  /** One of `CODES`, else the worker's or the engine's own; `null`: none. */
  code: string | null
  message: string
  more?: Pick<Problem, 'retry_at' | 'sign_in_url'>
}

/** The code a sentence begins with, and the sentence without it. */
function named(text: string): { code: string | null; words: string } {
  const found = CODE_FIRST.exec(text)
  if (!found) return { code: LOST_FIRST.exec(text)?.[1] ?? null, words: text }
  // Some say it twice.
  const again = new RegExp(`^(?:${found[1]}: )+`)
  const words = text.slice(found.index + found[0].length).replace(again, '')
  return { code: found[1], words }
}

const knownFirst = (own: unknown, said: string | null): string | null =>
  CODES.find((code) => code === own) ??
  said ??
  (isText(own) && own !== 'invocation_failed' ? own : null)

/**
 * iii's Node SDK passes on nothing of a failure but its message. So some
 * workers put all of it in there, as JSON: `{ failure | error, message? }`.
 * A service's own answer can stand at the end of a message in the same way.
 */
function unpacked(text: string): Failure | null {
  const [, before, json] = /^([^{]*)(\{.*\})\s*$/s.exec(text) ?? []
  let packed: unknown
  try {
    packed = json && JSON.parse(json)
  } catch {
    // Words that only look like it.
  }
  if (!isObject(packed)) return null
  const { failure, error, message } = packed
  const whole = [failure, error].find(isObject)
  const said = [message, failure, whole?.said, whole?.message, error].find(
    isText,
  )
  const inFront = named(before)
  // What a service said can be JSON once more.
  const { code, words } = named(said ?? '')
  const own = knownFirst((whole ?? packed).code, inFront.code ?? code)
  if (!said && !whole && inFront.words)
    return { code: own, message: inFront.words.replace(/:\s*$/, '') }
  if (!said)
    return {
      code: own ?? 'unavailable',
      message: 'Its worker failed and didn’t say how.',
    }
  return {
    // It says why, but not whether anything was done.
    code: own ?? (whole ? 'unclear' : null),
    message: errorMessage({ message: words }),
    more: {
      ...(isText(whole?.retry_at) ? { retry_at: whole.retry_at } : {}),
      ...(isText(whole?.sign_in_url) ? { sign_in_url: whole.sign_in_url } : {}),
    },
  }
}

function failureOf(error: unknown): Failure {
  const { code: own, message } = isObject(error)
    ? (error as { code?: unknown; message?: unknown })
    : { code: null, message: error }
  const text = (isText(message) ? message : errorMessage(error)).replace(
    ENGINE_FIRST,
    '',
  )
  const outer = isText(own) ? own : null
  const packed = unpacked(text)
  if (packed) return { ...packed, code: packed.code ?? outer }
  const { code, words } = named(text)
  return { code: knownFirst(own, code) ?? outer, message: words }
}

/** A failed call in the words of an answer's `problems`. */
export function problemOf(error: unknown): Problem {
  if (isFunctionNotFound(error))
    return {
      code: 'unavailable',
      message: 'Its worker isn’t running at the moment.',
    }
  const { code: own, message, more } = failureOf(error)
  // A sentence can speak of a time-out that isn't its own.
  const isLate =
    own === 'TIMEOUT' ||
    ((own === null || own === 'invocation_failed') &&
      /time(d)? ?out/i.test(message))
  const code =
    CODES.find((name) => name === own) ?? (isLate ? 'timeout' : 'unavailable')
  return { code, message, ...more }
}

/**
 * No answer came back, or the worker got none itself: a write may have been
 * done all the same. Any other code is a refusal, also one not known here.
 */
export function gotNoAnswer(error: unknown): boolean {
  const { code } = problemOf(error)
  if (code === 'timeout' || code === 'unclear') return true
  // `offline`: no connection was made, so nothing was sent.
  if (code !== 'unavailable') return false
  const { code: own } = failureOf(error)
  return own === null || LOST.includes(own)
}
