import { expect, it, vi } from 'vitest'
import { callWorker, problemOf } from './calls'

const answer = vi.hoisted(() => vi.fn())
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({ call: answer }),
}))

it('has every list, also those a worker leaves out when they are empty', async () => {
  answer.mockResolvedValue({ read_at: 'now' })
  expect(await callWorker('made-up', 'list')).toEqual({
    items: [],
    problems: [],
    read_at: 'now',
  })
})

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

it('takes the code an error has as a field', () => {
  const error = Object.assign(new Error('Somebody pushed.'), {
    code: 'head_moved',
  })
  expect(problemOf(error).code).toBe('head_moved')
})
