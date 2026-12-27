import { describe, expect, it } from 'vitest'
import { findLines, linesAt, linesOf } from './file-diff-lines'

it('reads lines without their line ends', () => {
  expect(linesOf('a\r\nb\r\n')).toEqual(['a', 'b'])
  expect(linesOf('a\n\n')).toEqual(['a', ''])
  expect(linesOf('')).toEqual([])
})

it('reads nothing unless every line exists', () => {
  expect(linesAt('a\nb\nc\n', 2, 3)).toEqual(['b', 'c'])
  expect(linesAt('a\nb\nc\n', 3, 4)).toEqual([])
  expect(linesAt('a\nb\nc\n', 0, 2)).toEqual([])
  expect(linesAt('a\nb\nc\n', 3, 2)).toEqual([])
})

describe('findLines', () => {
  it('finds them where they were, also when others say the same', () => {
    expect(findLines('a\nb\na\n', 3, ['a'])).toBe(3)
  })

  it('finds them moved down or up', () => {
    expect(findLines('new\na\nb\nc\n', 2, ['b', 'c'])).toBe(3)
    expect(findLines('b\nc\n', 2, ['b', 'c'])).toBe(1)
  })

  it('does not guess between two places', () => {
    expect(findLines('b\nx\ny\nb\n', 2, ['b'])).toBeNull()
  })

  it('does not find changed lines, or ones far away', () => {
    expect(findLines('a\nB\n', 2, ['b'])).toBeNull()
    expect(findLines(`${'x\n'.repeat(300)}b\n`, 1, ['b'])).toBeNull()
  })
})
