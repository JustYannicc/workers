import type { FileDiffComment } from '@iii-dev/console-ui'
import { describe, expect, it } from 'vitest'
import { type DiffCommentPlace, diffCommentText } from '../diff-comment'

const comment = (over: Partial<FileDiffComment> = {}): FileDiffComment => ({
  side: 'new',
  first: 12,
  last: 13,
  lines: ['let a = 1', 'let b = 2'],
  changed: false,
  comment: 'Make both constant.',
  ...over,
})
const place = (over: Partial<DiffCommentPlace> = {}): DiffCommentPlace => ({
  path: '/w/src/a.ts',
  onDisk: false,
  removed: true,
  versions: 'HEAD to working copy',
  ...over,
})

describe('diffCommentText', () => {
  it('names lines that are on disk with the reference the chat reads', () => {
    expect(diffCommentText(comment(), place({ onDisk: true }))).toBe('#file(/w/src/a.ts:12-13)\nMake both constant.')
    expect(diffCommentText(comment({ last: 12 }), place({ onDisk: true }))).toBe(
      '#file(/w/src/a.ts:12)\nMake both constant.',
    )
  })

  it('quotes removed lines, which no reference can name', () => {
    expect(diffCommentText(comment({ side: 'old' }), place())).toBe(
      [
        '/w/src/a.ts, removed lines 12 to 13 (HEAD to working copy):',
        '```',
        'let a = 1',
        'let b = 2',
        '```',
        'Make both constant.',
      ].join('\n'),
    )
  })

  it('does not call lines removed when one of them is still there', () => {
    expect(diffCommentText(comment({ side: 'old' }), place({ removed: false }))).toMatch(
      /^\/w\/src\/a\.ts, old lines 12 to 13 \(/,
    )
  })

  it("quotes a commit's lines with the short commits", () => {
    const text = diffCommentText(comment({ last: 12, lines: ['x'] }), place({ versions: '1a2b3c4 to 0d5b60e' }))
    expect(text).toBe('/w/src/a.ts, line 12 (1a2b3c4 to 0d5b60e):\n```\nx\n```\nMake both constant.')
  })

  it('quotes lines the file no longer has as they were', () => {
    const text = diffCommentText(comment({ changed: true }), place({ onDisk: true }))
    expect(text).toMatch(/^\/w\/src\/a\.ts, lines 12 to 13 \(HEAD to working copy, changed since\):\n```\nlet a = 1\n/)
  })

  it('cuts a long selection and counts the rest', () => {
    const lines = Array.from({ length: 61 }, (_, at) => `line ${at + 1}`)
    const cut = diffCommentText(comment({ lines, last: 72 }), place()).split('\n')
    expect(cut.slice(-4)).toEqual(['line 60', '```', '(1 more line not quoted)', 'Make both constant.'])
    const whole = diffCommentText(comment({ lines: lines.slice(0, 60), last: 71 }), place()).split('\n')
    expect(whole.slice(-3)).toEqual(['line 60', '```', 'Make both constant.'])
  })

  it('fences lines that hold a fence with a longer one', () => {
    const text = diffCommentText(comment({ lines: ['````md', '```', '````'] }), place())
    expect(text.split('\n').slice(1, 6)).toEqual(['`````', '````md', '```', '````', '`````'])
  })

  it('quotes where the path would end the reference early', () => {
    const text = diffCommentText(comment(), place({ path: '/w/app/(shop)/page.tsx', onDisk: true }))
    expect(text).not.toContain('#file(')
    expect(text).toMatch(/^\/w\/app\/\(shop\)\/page\.tsx, lines 12 to 13 /)
  })

  it("names a file outside the IDE's folder without dots", () => {
    const text = diffCommentText(comment(), place({ path: '/w/a/b/../../c.ts', onDisk: true }))
    expect(text).toMatch(/^#file\(\/w\/c\.ts:/)
  })
})
