import { afterEach, expect, it, vi } from 'vitest'
import { forgetHostTimeForTests, noteHostTime } from '@/lib/host-clock'
import { deriveSubagentElapsedMs } from './lineage/AgentElapsed'

const HOST = 1_800_000_000_000

afterEach(() => {
  vi.useRealTimers()
  forgetHostTimeForTests()
})

it.each([3 * 60_000, 0, -3 * 60_000])(
  'counts a running sub-agent by the host’s clock on a device %i ms off',
  (off) => {
    vi.useFakeTimers()
    vi.setSystemTime(HOST + off)
    noteHostTime(HOST)
    expect(
      deriveSubagentElapsedMs({
        status: 'running',
        startedAt: HOST - 20_000,
        completedAt: null,
      }),
    ).toBe(20_000)
  },
)
