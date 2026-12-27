import { expect, it, vi } from 'vitest'
import { callWorker } from './calls'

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
