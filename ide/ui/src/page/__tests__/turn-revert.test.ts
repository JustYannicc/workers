import { describe, expect, it } from 'vitest'
import {
  describeRevert,
  describeTurnRevert,
  lastRevertible,
  type RevertFileResult,
  revertQuestion,
} from '../turn-revert'
import type { SessionTurnSummary } from '../turns'

const done = (path: string): RevertFileResult => ({ path, kind: 'modified', action: 'restored', success: true })
const left = (path: string): RevertFileResult => ({
  path,
  kind: 'modified',
  action: 'unavailable',
  success: false,
  error: 'nothing was kept',
})

const note = (results: RevertFileResult[], unlisted?: string) =>
  describeRevert({
    session_id: 's',
    turn_id: 't',
    results,
    reverted: results.filter((r) => r.success).length,
    failed: results.filter((r) => !r.success).length,
    unlisted,
  })

describe('the note after undoing a turn', () => {
  it('names what stayed as it was, and why', () => {
    expect(note([done('/w/a.md'), left('/w/inner/b.md')])).toBe(
      'reverted 1, 1 could not be reverted (b.md): nothing was kept',
    )
  })

  it('names three and counts the rest', () => {
    const many = ['a', 'b', 'c', 'd', 'e'].map((name) => left(`/w/${name}.md`))
    expect(note(many)).toBe(
      'reverted 0, 5 could not be reverted (a.md, b.md, c.md, 2 more): nothing was kept',
    )
  })

  it('says it short when everything went back', () => {
    expect(note([done('/w/a.md')])).toBe('reverted 1 file')
  })

  it('names the new files that stay, and calls that no failure', () => {
    const stays = (path: string): RevertFileResult => ({ path, kind: 'created', action: 'left', success: false })
    const results = [done('/w/a.md'), stays('/w/new.md'), stays('/w/src/b.md')]
    const result = { session_id: 's', turn_id: 't', results, reverted: 1, failed: 0 }
    const left = ['/w/new.md', '/w/src/b.md']
    const short = (path: string) => path.replace('/w/', '')
    expect(describeRevert({ ...result, left }, short)).toBe(
      'reverted 1 file. New files that stay, as they can be the only copies: new.md, src/b.md',
    )
    const only = { ...result, results: results.slice(1), reverted: 0, left }
    expect(describeRevert(only, short)).toBe(
      'New files that stay, as they can be the only copies: new.md, src/b.md',
    )
    const many = Array.from({ length: 22 }, (_, n) => `/w/${n}`)
    expect(describeRevert({ ...result, left: many }, short)).toMatch(/: 0, 1, .*, 19, 2 more$/)
  })

  it('says when the turn changed more than its list names', () => {
    expect(note([done('/w/a.md')], 'the list was full')).toBe(
      'reverted 1 file. Other changes may still be there: the list was full',
    )
  })
})

describe('the question before undoing a turn', () => {
  it('gives no number, and says what stays', () => {
    const plain = describeTurnRevert()
    expect(plain).toBe(
      'The files this turn changed go back to how they were before it. ' +
        'New files go only if they still hold exactly what a file function wrote; the others stay and are named afterwards. ' +
        'Later edits to files that go back are lost.',
    )
    expect(describeTurnRevert(null)).toBe(plain)
    expect(describeTurnRevert('the turn changed more files than its list holds')).toMatch(
      /The turn may have changed more, and that stays as it is now: the turn changed more files than its list holds\. Later edits/,
    )
  })
})

const turn = (id: string, extra: Partial<SessionTurnSummary> = {}): SessionTurnSummary => ({
  turn_id: id,
  started_at: 1,
  ended_at: 2,
  file_count: 2,
  files: [],
  ...extra,
})

describe('revertQuestion', () => {
  it('names the turn, and what is lost', () => {
    const asked = revertQuestion(turn('t', { unlisted: 'the list was full' }), 'Rename the page', 0)
    expect(asked.title).toBe('Revert "Rename the page"?')
    expect(asked.description).toBe(describeTurnRevert('the list was full'))
  })

  it('names the one file when only that goes back', () => {
    const asked = revertQuestion(turn('t'), 'Rename the page', 0, ['/repo/src/page.ts'])
    expect(asked).toMatchObject({ title: 'Revert page.ts?', confirmLabel: 'Revert file' })
  })

  it('says in the same question that unsaved edits go too', () => {
    const plain = revertQuestion(turn('t'), 'Rename the page', 0)
    expect(plain.description).not.toContain('Unsaved')
    for (const paths of [undefined, ['/repo/src/page.ts']]) {
      const asked = revertQuestion(turn('t'), 'Rename the page', 2, paths)
      expect(asked.description).toContain('Unsaved changes in 2 open files are lost too.')
      expect(asked.tone).toBe('danger')
    }
  })

  it('still asks about a turn the list does not hold', () => {
    expect(revertQuestion(undefined, undefined, 0)).toMatchObject({ title: 'Revert this turn?' })
  })
})

describe('lastRevertible', () => {
  it('is the newest turn, unless it still runs', () => {
    const older = turn('old')
    expect(lastRevertible([turn('new'), older], null)?.turn_id).toBe('new')
    expect(lastRevertible([turn('new', { ended_at: null }), older], null)).toBeNull()
    expect(lastRevertible([turn('new'), older], 'new')).toBeNull()
    expect(lastRevertible([], null)).toBeNull()
  })

  it('is about the last turn that changed something', () => {
    const answered = turn('answered', { file_count: 0 })
    expect(lastRevertible([answered, turn('old')], null)?.turn_id).toBe('old')
    expect(lastRevertible([answered], null)).toBeNull()
  })
})
