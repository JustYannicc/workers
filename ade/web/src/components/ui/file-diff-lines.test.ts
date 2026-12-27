import { parseDiffFromFile, type SelectedLineRange } from '@pierre/diffs'
import { describe, expect, it } from 'vitest'
import {
  linesAt,
  linesOfSelection,
  lineWords,
  rangeOf,
  rowsOf,
} from './file-diff-lines'

const rowsBetween = (before: string, after: string) =>
  rowsOf(
    parseDiffFromFile(
      { name: 'a.txt', contents: before },
      { name: 'a.txt', contents: after },
    ),
  )
const rows = rowsBetween(
  'one\ntwo\nthree\nfour\n',
  'one\nTWO\nand a half\nthree\nfour\n',
)

describe('rowsOf', () => {
  it('lists the lines as the unified diff shows them', () => {
    expect(rows).toEqual([
      { hunk: 0, old: 1, new: 1 },
      { hunk: 0, old: 2 },
      { hunk: 0, new: 2 },
      { hunk: 0, new: 3 },
      { hunk: 0, old: 3, new: 4 },
      { hunk: 0, old: 4, new: 5 },
    ])
  })

  it('knows the unchanged lines outside of the hunks too', () => {
    const lines = Array.from({ length: 40 }, (_, at) => `line ${at + 1}`)
    const text = (all: string[]) => `${all.join('\n')}\n`
    const after = lines.map((line, at) => (at === 19 ? 'new' : line))
    const all = rowsBetween(text(lines), text(after))
    expect(all).toHaveLength(41)
    expect(all[0]).toEqual({ old: 1, new: 1 })
    expect(all[40]).toEqual({ old: 40, new: 40 })
    expect(all[19]).toEqual({ hunk: 0, old: 20 })
  })

  it('lists a created and a deleted file', () => {
    expect(rowsBetween('', 'a\nb\n')).toEqual([
      { hunk: 0, new: 1 },
      { hunk: 0, new: 2 },
    ])
    expect(rowsBetween('a\n', '')).toEqual([{ hunk: 0, old: 1 }])
  })
})

describe('linesOfSelection', () => {
  const of = (
    start: number,
    side: SelectedLineRange['side'],
    end: number,
    endSide = side,
  ) => linesOfSelection(rows, { start, side, end, endSide })

  it('takes added and unchanged lines from the new side, in either direction', () => {
    const lines = { side: 'new', first: 2, last: 4 }
    expect(of(2, 'additions', 4)).toEqual(lines)
    expect(of(4, 'additions', 2)).toEqual(lines)
  })

  it('takes removed lines from the old side, with the unchanged ones beside', () => {
    expect(of(2, 'deletions', 2)).toEqual({ side: 'old', first: 2, last: 2 })
    expect(of(1, 'additions', 2, 'deletions')).toEqual({
      side: 'old',
      first: 1,
      last: 2,
    })
  })

  it('keeps removed and added lines to the side it began on', () => {
    expect(of(2, 'deletions', 3, 'additions')).toEqual({
      side: 'old',
      first: 2,
      last: 2,
    })
    expect(of(3, 'additions', 2, 'deletions')).toEqual({
      side: 'new',
      first: 2,
      last: 3,
    })
  })

  it('names an unchanged line of the left half by its number now', () => {
    expect(of(3, 'deletions', 3)).toEqual({ side: 'new', first: 4, last: 4 })
  })

  it('finds nothing where there is no such line', () => {
    expect(of(99, 'additions', 99)).toBeNull()
  })
})

it('reads lines without their line ends, and none past the end', () => {
  expect(linesAt('a\r\nb\r\n', { first: 2, last: 3 })).toEqual(['b'])
  expect(linesAt('a\n\n', { first: 2, last: 2 })).toEqual([''])
  expect(linesAt('a\n', { first: 2, last: 2 })).toEqual([])
  expect(linesAt('', { first: 1, last: 1 })).toEqual([])
})

it('names lines in words and for the renderer', () => {
  expect(lineWords({ side: 'new', first: 3, last: 3 })).toBe('line 3')
  expect(lineWords({ side: 'old', first: 3, last: 5 })).toBe('old lines 3 to 5')
  expect(rangeOf({ side: 'old', first: 3, last: 5 })).toEqual({
    start: 3,
    end: 5,
    side: 'deletions',
  })
})
