import { beforeEach, describe, expect, it, vi } from 'vitest'
import { getIiiClient } from '@/lib/iii-client'
import { listGrantedDirs, revokeDir } from './filesystem-grants'

vi.mock('@/lib/iii-client', () => ({ getIiiClient: vi.fn() }))

const call = vi.fn()

beforeEach(() => {
  call.mockReset()
  vi.mocked(getIiiClient).mockResolvedValue({ call } as never)
})

describe('granted folders', () => {
  it('tells what one session may use from what all may', async () => {
    call.mockResolvedValue({ roots: ['/all', '/one'], every_session: ['/all'] })
    expect(await listGrantedDirs('s-1')).toEqual({
      dirs: { session: ['/one'], everySession: ['/all'] },
      supported: true,
    })
  })

  it('takes everything for the session from an older harness', async () => {
    call.mockResolvedValue({ roots: ['/one'] })
    expect((await listGrantedDirs('s-1')).dirs).toEqual({
      session: ['/one'],
      everySession: [],
    })
  })

  it('revokes for every session only when asked to', async () => {
    call.mockResolvedValue({ roots: [], every_session: [] })
    await revokeDir('s-1', '/one', false)
    await revokeDir('s-1', '/all', true)
    expect(call.mock.calls.map(([, payload]) => payload)).toEqual([
      { session_id: 's-1', root: '/one' },
      { session_id: 's-1', root: '/all', every_session: true },
    ])
  })
})
