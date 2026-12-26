import { expect, it, vi } from 'vitest'
import { getIiiClient } from '@/lib/iii-client'
import type { PendingApprovalRecord } from '@/types/iii-agent-event'
import { realBackend } from './real'

vi.mock('@/lib/iii-client', () => ({ getIiiClient: vi.fn() }))

const record = (
  over: Partial<PendingApprovalRecord>,
): PendingApprovalRecord => ({
  function_call_id: 'fc-1',
  function_id: 'mail::send',
  session_id: 's-1',
  turn_id: 't-1',
  pending_at: 1,
  expires_at: 1000,
  status: 'pending',
  ...over,
})

it('keeps what an event brought over an older catch-up read', async () => {
  let created = (_record: PendingApprovalRecord) => {}
  let answer = (_list: { pending: PendingApprovalRecord[] }) => {}
  const call = vi.fn(
    () =>
      new Promise((resolve) => {
        answer = resolve
      }),
  )
  vi.mocked(getIiiClient).mockResolvedValue({
    browserId: 'b',
    on: (id: string, handler: typeof created) => {
      if (id.includes('pending_created')) created = handler
      return () => {}
    },
    observe: () => () => {},
    call,
  } as never)
  const seen: unknown[] = []
  const stop = realBackend.watchApprovals?.({ sessionId: 's-1' }, (event) => {
    if (event.kind === 'fcall-start') {
      seen.push([event.functionCallId, event.answerAt?.name])
    }
  })
  await vi.waitFor(() => expect(call).toHaveBeenCalled())
  created(
    record({ decide_at: { name: 'Desk', href: 'https://desk.example.com/' } }),
  )
  answer({ pending: [record({}), record({ function_call_id: 'fc-2' })] })
  await vi.waitFor(() => expect(seen).toHaveLength(2))
  expect(seen).toEqual([
    ['fc-1', 'Desk'],
    ['fc-2', undefined],
  ])
  stop?.()
})
