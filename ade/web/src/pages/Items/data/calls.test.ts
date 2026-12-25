import { expect, it } from 'vitest'
import { problemOf } from './calls'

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
