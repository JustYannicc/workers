import { briefOf } from '@iii-dev/console-ui/result-brief'
import { describe, expect, it } from 'vitest'
import { resultSummary } from '@/components/function-call/row-summary'
import type { FunctionCallRenderer } from '@/types/injectable-ui'
import {
  briefFunctions,
  briefOutput,
  isBriefOfAnother,
  OWN_BRIEF_ROWS,
} from './brief-rows'

const line = 'const answer = 42 // a line of the file\n'
const entry = (n: number) => ({
  name: `file-${n}.ts`,
  path: `/work/src/file-${n}.ts`,
  kind: 'file',
  size: 1_000 + n,
})
const entries = Array.from({ length: 90 }, (_, n) => entry(n))
const matches = entries.map(({ path }, n) => ({ path, line: n, text: line }))

/** What each function answers, longer than a brief leaves whole. */
const outputs: Record<string, unknown[]> = {
  'coder::read-file': [
    {
      path: '/work/a.ts',
      content: line.repeat(90),
      is_utf8: true,
      total_lines: 90,
      more_lines: false,
    },
    {
      results: [1, 2, 3].map((n) => ({
        path: `/work/${n}.ts`,
        success: true,
        content: line.repeat(40),
      })),
    },
  ],
  'coder::search': [
    { content_matches: matches, path_matches: entries, truncated: true },
    { content_matches: matches, truncated: false },
  ],
  'coder::tree': [
    {
      path: '/work/src',
      root: { name: 'src', kind: 'dir', children: entries },
    },
  ],
  'coder::list-folder': [
    {
      path: '/work/src',
      entries,
      page: 1,
      page_size: 90,
      total: 90,
      has_more: false,
    },
  ],
}

const renderer = (
  extra: Partial<FunctionCallRenderer>,
): FunctionCallRenderer => ({
  id: 'orders/page.js#calls',
  isMatch: (functionId) => functionId === 'orders::list',
  tryRender: () => null,
  ...extra,
})

describe('the calls the console words itself', () => {
  it('has outputs of each to compare', () => {
    expect(Object.keys(outputs).sort()).toEqual([...OWN_BRIEF_ROWS].sort())
  })

  it.each(
    Object.entries(outputs).flatMap(([name, all]) =>
      all.map((details) => ({ name, details })),
    ),
  )('says the same of $name from a brief', ({ details }) => {
    const whole = {
      content: [{ type: 'text', text: JSON.stringify(details) }],
      details,
    }
    const brief = briefOf(whole)
    expect(brief).not.toBeNull()
    expect(resultSummary(briefOutput(brief ?? undefined))).toBe(
      resultSummary(whole),
    )
  })
})

describe('briefFunctions', () => {
  it('asks for the console rows, and for those a renderer names', () => {
    expect(briefFunctions([])).toEqual(OWN_BRIEF_ROWS)
    const named = renderer({ rowFromBrief: ['orders::list'] })
    expect(briefFunctions([named])).toContain('orders::list')
  })

  it('leaves one whole until everybody who words it agrees', () => {
    const named = renderer({ rowFromBrief: ['orders::list'] })
    const words = { rowSummary: () => null }
    expect(briefFunctions([named, renderer({})])).toContain('orders::list')
    expect(briefFunctions([named, renderer(words)])).not.toContain(
      'orders::list',
    )
    // A worker that begins to word the console's own rows has not agreed yet.
    const coder = renderer({
      ...words,
      isMatch: (functionId) => functionId === 'coder::search',
    })
    expect(briefFunctions([coder])).not.toContain('coder::search')
    expect(briefFunctions([coder])).toContain('coder::read-file')
  })

  it('leaves one whole that stays on show, or whose owner cannot be asked', () => {
    const shown = renderer({
      rowFromBrief: ['orders::list'],
      metadata: { display: true },
    })
    expect(briefFunctions([shown])).not.toContain('orders::list')
    const broken = renderer({
      rowSummary: () => null,
      isMatch: () => {
        throw new Error('no')
      },
    })
    expect(briefFunctions([broken])).toEqual([])
  })
})

describe('isBriefOfAnother', () => {
  const output = (text: string) => ({
    content: [{ type: 'text', text }],
    details: null,
  })
  const brief = briefOf(output(`Grüße 👋\n${line.repeat(90)}`))

  it('tells a result that has changed from the one held', () => {
    if (!brief) throw new Error('no brief')
    expect(
      isBriefOfAnother(brief, output(`Grüße 👋\n${line.repeat(90)}`)),
    ).toBe(false)
    expect(
      isBriefOfAnother(brief, output(`Grüße 👋\n${line.repeat(91)}`)),
    ).toBe(true)
    expect(isBriefOfAnother(brief, { error: { message: 'no' } })).toBe(true)
  })
})
