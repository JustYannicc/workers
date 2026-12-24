import { describe, expect, it } from 'vitest'
import { middleTruncateName, middleTruncatePath } from './middle-truncate'

/** One unit per character, so a width is a character count. */
const within = (max: number) => (text: string) => text.length <= max

const PATH = '~/iii/projects/test-machines/iii-activity-monitor'

describe('middleTruncatePath', () => {
  it('leaves a path that fits alone', () => {
    expect(middleTruncatePath(PATH, within(PATH.length))).toBe(PATH)
  })

  it('drops the middle, keeping the start and the whole final folder', () => {
    const shown = middleTruncatePath(PATH, within(43))
    expect(shown).toBe('~/iii/projects/tes…nes/iii-activity-monitor')
    expect(shown.length).toBeLessThanOrEqual(43)
  })

  it('uses all the room it has', () => {
    for (let width = 22; width < PATH.length; width++) {
      const shown = middleTruncatePath(PATH, within(width))
      expect(shown.length).toBe(width)
      expect(shown.endsWith('/iii-activity-monitor')).toBe(true)
      expect(shown.startsWith('~')).toBe(width > 22)
    }
  })

  it('never cuts the final folder name', () => {
    expect(middleTruncatePath(PATH, within(5))).toBe('…/iii-activity-monitor')
    expect(middleTruncatePath('/Users/arihant/', within(4))).toBe('…/arihant')
    expect(middleTruncatePath('repos', within(2))).toBe('repos')
  })
})

describe('middleTruncateName', () => {
  const within = (room: number) => (text: string) => text.length <= room
  const long = 'fix/sidebar-jumps-when-the-window-is-resized-in-split-view'

  it('keeps the start of a branch and the words that end it', () => {
    expect(middleTruncateName(long, within(80))).toBe(long)
    expect(middleTruncateName(long, within(24))).toBe(
      'fix/sidebar-j…split-view',
    )
    // Even where only a word of its start has room.
    expect(middleTruncateName(long, within(14))).toBe('fix…split-view')
  })

  it('keeps a short last part whole, and ends on a word', () => {
    expect(
      middleTruncateName('feature/checkout/tax-rounding', within(22)),
    ).toBe('feature/c…tax-rounding')
    expect(middleTruncateName('perf/the-other-build-machine', within(16))).toBe(
      'perf/the…machine',
    )
  })

  it('leaves a name without a middle to the end cut', () => {
    expect(middleTruncateName('main-branch', within(5))).toBe('main-branch')
  })
})
