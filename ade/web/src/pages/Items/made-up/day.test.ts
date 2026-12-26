import { parsePatch } from 'diff'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type {
  FileAnswer,
  FilesAnswer,
  Item,
  ItemAnswer,
  ListAnswer,
  ListRequest,
} from '../types'
import type * as Day from './day'

const LATE = 'pull_request:github.com/made-up-harbor/ferry#482'
const ICONS = 'pull_request:github.com/made-up-harbor/lantern-ui#240'
const WIND = 'pull_request:git.example.com/north-pier/crane-control#73'

let day: typeof Day
const ask = <Answer>(name: string, input: object = {}) =>
  day.madeUp[name](input) as Answer
const list = (input: Partial<ListRequest> = {}) =>
  ask<ListAnswer>('list', { kind: 'pull_request', mine: 'any', ...input })
const failing = (name: string, input: object) => {
  try {
    day.madeUp[name](input)
  } catch (error) {
    return (error as { code?: string }).code
  }
}

// Writes change the day, so each test gets a new one.
beforeEach(async () => {
  vi.resetModules()
  day = await import('./day')
})

describe('the promises of the format', () => {
  it('has rows with their own lower-case id and checks that add up', () => {
    expect(new Set(day.rows.map(({ id }) => id)).size).toBe(day.rows.length)
    for (const { id, checks } of day.rows) {
      expect(id).toBe(id.toLowerCase())
      if (checks)
        expect(checks.total).toBe(
          checks.passed + checks.failed + checks.running,
        )
    }
  })

  it('lists the same checks as the row counts', () => {
    for (const { id, checks } of day.rows) {
      const listed = day.answerOf(id).checks
      if (!checks || !listed) continue
      const count = (state: string) =>
        listed.filter((one) => one.state === state && !one.optional).length
      expect([id, count('failed'), count('running')]).toEqual([
        id,
        checks.failed,
        checks.running,
      ])
      expect(count('waiting')).toBe(checks.waiting ?? 0)
    }
  })

  it('offers only actions that it has a function for', () => {
    for (const { id } of day.rows) {
      const { can, talk } = day.answerOf(id)
      const all = [
        ...can,
        ...talk.flatMap((entry) => [
          ...(entry.can ?? []),
          ...(entry.replies ?? []).flatMap((reply) => reply.can ?? []),
        ]),
      ]
      for (const { function_id } of all)
        expect(day.madeUp).toHaveProperty([function_id])
    }
  })

  it('has patches that can be read, with as many lines as they claim', () => {
    for (const { id, kind } of day.rows) {
      if (kind === 'issue') continue
      for (const file of day.filesOf(id).files) {
        if (!file.patch) continue
        const [{ hunks }] = parsePatch(file.patch)
        const lines = hunks.flatMap((hunk) => hunk.lines)
        const count = (sign: string) =>
          lines.filter((line) => line.startsWith(sign)).length
        expect([file.path, count('+'), count('-')]).toEqual([
          file.path,
          file.additions,
          file.deletions,
        ])
      }
    }
  })

  it('has threads on lines that are in the patch', () => {
    for (const id of [LATE, WIND]) {
      const { files, threads } = day.filesOf(id)
      const current = threads.filter(({ on }) => !on?.outdated)
      expect(current.length).toBeGreaterThan(0)
      for (const { on } of current) {
        const patch = files.find(({ path }) => path === on?.path)?.patch
        const inside = parsePatch(patch ?? '')[0].hunks.some((hunk) =>
          on?.new_line
            ? on.new_line >= hunk.newStart &&
              on.new_line < hunk.newStart + hunk.newLines
            : Number(on?.old_line) >= hunk.oldStart &&
              Number(on?.old_line) < hunk.oldStart + hunk.oldLines,
        )
        expect([on?.path, inside]).toEqual([on?.path, true])
      }
    }
  })
})

describe('the list', () => {
  it('leads through all rows without doubles, in every order', () => {
    for (const sort of ['updated', 'created', 'oldest'] as const) {
      const places = [
        ...new Set(
          day.rows.map(({ host, scope }) =>
            host === 'github.com' ? scope : `${host}/${scope}`,
          ),
        ),
      ]
      const seen: Item[] = []
      let cursor: string | undefined
      do {
        const page = list({
          places,
          mine: undefined,
          state: 'all',
          limit: 7,
          sort,
          cursor,
        })
        seen.push(...page.items)
        cursor = page.next ?? undefined
      } while (cursor)
      const all = day.rows.filter(({ kind }) => kind === 'pull_request')
      expect(new Set(seen.map(({ id }) => id)).size).toBe(all.length)
      expect(seen).toHaveLength(all.length)
    }
  })

  it('finds a number with and without its mark, words, and an address', () => {
    for (const search of [
      '#482',
      '482',
      'late travellers',
      'https://github.com/made-up-harbor/ferry/pull/482',
    ])
      expect(list({ search }).items.map(({ label }) => label)).toEqual(['#482'])
  })

  it('leaves out the rows of a source that lacks a filter, and says so', () => {
    const { items, unsupported } = list({ filters: { checks: 'failed' } })
    expect(unsupported).toEqual(['checks'])
    expect(items.every(({ host }) => host === 'github.com')).toBe(true)
    expect(items.every(({ checks }) => checks?.failed)).toBe(true)
  })

  it('has its bad days', () => {
    const limit = list({ search: 'problem:limit' })
    expect(limit.items.length).toBeGreaterThan(0)
    expect(limit.late?.problem.retry_at).toBe(limit.problems[0].retry_at)
    const out = list({ search: 'problem:signed-out' })
    expect(out.problems[0].sign_in_url).toBeTruthy()
    expect(out.items.every(({ host }) => host === 'github.com')).toBe(true)
    expect(list({ search: 'problem:place' }).problems[0].place).toBeTruthy()
    expect(list({ search: 'problem:empty' }).items).toEqual([])
    expect(failing('list', { kind: 'issue', search: 'problem:fail' })).toBe(
      'unavailable',
    )
  })
})

describe('the code', () => {
  it('gives 450 files in parts, and the threads with the first one', () => {
    const paths = new Set<string>()
    let after: string | undefined
    let parts = 0
    do {
      const part = ask<FilesAnswer>('files', { id: ICONS, after })
      for (const { path } of part.files) paths.add(path)
      after = part.next ?? undefined
      parts += 1
    } while (after)
    expect([paths.size, parts]).toEqual([450, 5])
  })

  it('keeps a big patch back until its path is asked for', () => {
    const [big] = day.filesOf(LATE).files
    expect(big).toMatchObject({ no_patch: 'too_big' })
    expect(big.patch).toBeUndefined()
    const alone = ask<FilesAnswer>('files', { id: LATE, path: big.path })
    expect(alone.files[0].patch).toBeTruthy()
  })

  it('has every kind of file, and both sides of each', () => {
    const { files, head_sha } = day.filesOf(LATE)
    expect(new Set(files.map(({ status }) => status))).toEqual(
      new Set(['added', 'removed', 'modified', 'renamed']),
    )
    const kinds = (path: string) =>
      ['old', 'new'].map(
        (side) =>
          ask<FileAnswer>('file', { id: LATE, path, head_sha, side }).kind,
      )
    expect(kinds('src/notices/late.ts')).toEqual(['text', 'text'])
    expect(kinds('src/notices/old-banner.ts')).toEqual(['text', 'missing'])
    expect(kinds('docs/pictures/late-notice.png')).toEqual([
      'missing',
      'binary',
    ])
  })

  it('shows one commit without ticks and threads', () => {
    const whole = day.filesOf(LATE)
    const commit = whole.head_sha
    const { files, threads } = ask<FilesAnswer>('files', { id: LATE, commit })
    expect(files.length).toBeGreaterThan(0)
    expect(files.length).toBeLessThan(whole.files.length)
    expect(threads).toEqual([])
    expect(files.some((file) => 'viewed' in file || 'can' in file)).toBe(false)
  })

  it('refuses an old commit after a push, and an old base after a move', () => {
    const { item } = ask<ItemAnswer>('read', { id: ICONS })
    const head_sha = item.branch?.head_sha
    const { next } = ask<FilesAnswer>('files', { id: ICONS, head_sha })
    day.madeUp['made-up::pr::move-base']({ id: ICONS })
    expect(failing('files', { id: ICONS, head_sha })).toBe('base_moved')
    expect(failing('files', { id: ICONS, after: next })).toBe('base_moved')
    ask('read', { id: ICONS })
    expect(failing('files', { id: ICONS, head_sha })).toBeUndefined()
    day.madeUp['made-up::pr::push']({ id: ICONS })
    expect(failing('files', { id: ICONS, head_sha })).toBe('head_moved')
    expect(failing('files', { id: ICONS, after: next })).toBe('head_moved')
  })
})

describe('writes', () => {
  const act = (id: string, action: string, extra: object = {}) => {
    const found = day.answerOf(id).can.find((one) => one.action === action)
    if (!found) throw new Error(`${action} is not offered`)
    return day.madeUp[found.function_id]({ ...extra, ...found.input })
  }

  it('shows a comment, a label and a closed one at once, as new objects', () => {
    const before = day.answerOf(LATE)
    act(LATE, 'comment', { body: 'Hello' })
    act(LATE, 'labels', { add_labels: ['bug'], remove_labels: ['urgent'] })
    act(LATE, 'close')
    const after = day.answerOf(LATE)
    expect(after.talk.some(({ body }) => body?.value === 'Hello')).toBe(true)
    expect(after.item.labels?.map(({ name }) => name)).toEqual([
      'feature',
      'bug',
    ])
    expect(after.item.state.category).toBe('closed')
    expect(before.item.state.category).toBe('open')
    act(LATE, 'reopen')
    expect(day.answerOf(LATE).item.state.category).toBe('open')
  })

  it('sends comments on lines with the review, only for the seen commit', () => {
    const id = 'pull_request:github.com/made-up-harbor/tide-tables#118'
    const { head_sha, files } = day.filesOf(id)
    const on = { path: files[1].path, new_line: 3, head_sha }
    const review = { event: 'comment', comments: [{ on, body: 'Why?' }] }
    act(id, 'review', review)
    expect(day.filesOf(id).threads.at(-1)?.on).toEqual(on)
    day.madeUp['made-up::pr::push']({ id })
    expect(() => act(id, 'review', review)).toThrow(/newest commit/)
  })

  it('takes them one by one where a review has none, with its version', () => {
    const { can } = day.answerOf(WIND)
    const needs = (action: string) =>
      can.find((one) => one.action === action)?.needs?.map(({ of }) => of)
    expect(needs('review')).not.toContain('line_comments')
    expect(needs('comment')).toContain('line')
    const { head_sha, version } = day.filesOf(WIND)
    const on = { path: 'src/wind.rs', new_line: 1, head_sha, version }
    act(WIND, 'comment', { body: 'In knots?', on })
    expect(day.filesOf(WIND).threads.at(-1)?.on).toEqual(on)
  })

  it('answers and resolves a thread, and ticks a file', () => {
    const open = day
      .filesOf(LATE)
      .threads.find(({ resolved }) => !resolved) as FilesAnswer['threads'][0]
    for (const { function_id, input, action } of open.can ?? [])
      if (action === 'comment' || action === 'resolve')
        day.madeUp[function_id]({ body: 'Yes.', ...input })
    const { threads, files } = day.filesOf(LATE)
    const now = threads.find(({ id }) => id === open.id)
    expect(now?.resolved).toBe(true)
    expect(now?.replies?.at(-1)?.body?.value).toBe('Yes.')
    const file = files.find(({ changed_since }) => changed_since)
    const tick = file?.can?.[0]
    day.madeUp[tick?.function_id ?? '']({ ...tick?.input, viewed: true })
    const ticked = day.filesOf(LATE).files.find((f) => f.path === file?.path)
    expect(ticked).toMatchObject({ viewed: true })
    expect(ticked?.changed_since).toBeUndefined()
  })
})
