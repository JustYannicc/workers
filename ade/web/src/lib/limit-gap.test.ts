import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { createLimitGap } from './limit-gap'

const none = new Map()
let gap: ReturnType<typeof createLimitGap>
const open = () => [...gap.getSnapshot()]

beforeEach(() => {
  vi.useFakeTimers()
  gap = createLimitGap()
})
afterEach(() => {
  vi.useRealTimers()
})

it('holds from the failure to the record, and no longer than the record takes', () => {
  const heard = vi.fn()
  gap.subscribe(heard)
  gap.observe(['a', 'b'], none)
  expect(open()).toEqual(['a', 'b'])
  // The record is in, and its end is no new gap.
  gap.observe(['a', 'b'], new Map([['a', {}]]))
  expect(open()).toEqual(['b'])
  gap.observe(['a', 'b'], none)
  expect(open()).toEqual(['b'])
  vi.advanceTimersByTime(4_999)
  expect(open()).toEqual(['b'])
  vi.advanceTimersByTime(1)
  expect(open()).toEqual([])
  expect(heard).toHaveBeenCalledTimes(3)
  // Its failure stands, until it stops at a limit again.
  gap.observe(['a', 'b'], none)
  expect(open()).toEqual([])
  gap.observe(['a'], none)
  gap.observe(['a', 'b'], none)
  expect(open()).toEqual(['b'])
})
