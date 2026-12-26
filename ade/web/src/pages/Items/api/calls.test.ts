import { expect, it, vi } from 'vitest'
import { callWorker, gotNoAnswer, problemOf } from './calls'

const answer = vi.hoisted(() => vi.fn())
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({ call: answer }),
}))

it('has every list, also those a worker leaves out when they are empty', async () => {
  answer.mockResolvedValue({ can: ['close'], read_at: 'now' })
  expect(await callWorker('made-up', 'read')).toEqual({
    can: ['close'],
    talk: [],
    unread: [],
    problems: [],
    read_at: 'now',
  })
})

it('reads the code a message begins with, also behind the engine’s own words', () => {
  expect(
    problemOf(new Error('invocation_failed: head_moved: Somebody pushed.')),
  ).toEqual({ code: 'head_moved', message: 'Somebody pushed.' })
})

it('knows a text that somebody else has changed for a refusal', () => {
  const refused = new Error('invocation_failed: changed: Nothing was written.')
  expect(problemOf(refused).code).toBe('changed')
  expect(gotNoAnswer(refused)).toBe(false)
  const twice = { code: 'changed', message: 'changed: Nothing was written.' }
  expect(problemOf(twice)).toEqual({
    code: 'changed',
    message: 'Nothing was written.',
  })
  expect(gotNoAnswer(twice)).toBe(false)
  // The same word in a sentence is no code.
  const said = 'The connection has changed: try again.'
  expect(problemOf(new Error(said)).message).toBe(said)
})

it('takes no code out of the middle of a sentence', () => {
  const message = 'The branch was not_found in this list'
  expect(problemOf(new Error(message))).toEqual({
    code: 'unavailable',
    message,
  })
})

it('tells a call without an answer from a refused one', () => {
  expect(problemOf(new Error('Call timed out after 30000 ms')).code).toBe(
    'timeout',
  )
})

it('takes a refusal with a code it doesn’t know for a refusal', () => {
  const refused = Object.assign(new Error('Not mergeable.'), {
    code: 'not_mergeable',
  })
  expect(gotNoAnswer(refused)).toBe(false)
  expect(gotNoAnswer(new Error('The connection closed.'))).toBe(true)
  const late = Object.assign(new Error('Too long.'), { code: 'TIMEOUT' })
  expect(gotNoAnswer(late)).toBe(true)
  // The worker went away in the middle of it.
  const stopped = { code: 'invocation_stopped', message: 'Invocation stopped' }
  expect(gotNoAnswer(stopped)).toBe(true)
  const cut = { code: 'invocation_error', message: 'result channel closed' }
  expect(gotNoAnswer(cut)).toBe(true)
  const gone = { code: 'function_not_found', message: 'No such function.' }
  expect(gotNoAnswer(gone)).toBe(false)
})

it('believes the worker when it says that nobody knows', () => {
  const failed = (message: string) =>
    gotNoAnswer(
      Object.assign(new Error(message), { code: 'invocation_failed' }),
    )
  expect(failed('unavailable: It may have happened or not.')).toBe(true)
  expect(failed('invocation_failed: unavailable: EOF')).toBe(true)
  expect(failed('timeout: No answer in 30 s.')).toBe(true)
  expect(failed('offline: No connection to the service.')).toBe(false)
  expect(failed('offline: dial tcp: i/o timeout')).toBe(false)
  // Another code whose words speak of it.
  expect(failed('unavailable: the runner is offline: 502')).toBe(true)
  // Its code can be all that is left of it.
  expect(gotNoAnswer(new Error('merge_unknown: Try again.'))).toBe(false)
  expect(gotNoAnswer(new Error('offline: No connection.'))).toBe(false)
  expect(failed('github::pr::comment: gh exited 1: no')).toBe(false)
})

it('takes the code an error has as a field', () => {
  const error = Object.assign(new Error('Somebody pushed.'), {
    code: 'head_moved',
  })
  expect(problemOf(error).code).toBe('head_moved')
})
