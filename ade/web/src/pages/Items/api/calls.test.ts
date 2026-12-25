import { expect, it } from 'vitest'
import { gotNoAnswer, problemOf } from './calls'

it('reads the code a message begins with, also behind the engine’s own words', () => {
  expect(
    problemOf(new Error('invocation_failed: head_moved: Somebody pushed.')),
  ).toEqual({ code: 'head_moved', message: 'Somebody pushed.' })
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

it('takes the code an error has as a field', () => {
  const error = Object.assign(new Error('Somebody pushed.'), {
    code: 'head_moved',
  })
  expect(problemOf(error).code).toBe('head_moved')
})
