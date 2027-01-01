/** A look for calls (`lib/chat-calls.ts`) on the line of one call. */
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it, vi } from 'vitest'
import type { CallsLook } from '@/lib/chat-calls'
import type { FunctionCallMessage } from '@/types/chat'
import { FunctionCallCard } from './FunctionCallCard'

vi.mock('@/lib/ui-slots', () => ({
  useExtRenderers: () => [],
  getExtPage: () => undefined,
}))

const LOG: CallsLook = {
  line: ['time', 'state', 'words', 'took', 'count'],
  letters: 'mono',
  height: 'low',
  failed: 'color',
}

const html = (
  look: CallsLook | null,
  extra: Partial<FunctionCallMessage> = {},
  waitingOnPerson = false,
) =>
  renderToStaticMarkup(
    <FunctionCallCard
      callsLook={look}
      message={{
        id: 'm1',
        role: 'function-call',
        functionId: 'demo::list',
        description: 'List the files',
        createdAt: new Date(2026, 0, 2, 13, 4, 5).getTime(),
        input: { folder: 'src' },
        output: [1, 2, 3, 4],
        durationMs: 1200,
        ...extra,
      }}
      waitingOnPerson={waitingOnPerson}
    />,
  )

const order = (markup: string, ...pieces: string[]) => {
  const at = pieces.map((piece) => markup.indexOf(piece))
  expect(at).not.toContain(-1)
  expect(at).toEqual([...at].sort((a, b) => a - b))
}

describe('the line of a call', () => {
  it('stands as the look has it', () => {
    const line = html(LOG)
    order(
      line,
      'chat-tool-row__time',
      'chat-tool-row__status',
      'List the files',
      '1.2s · 4 results',
    )
    expect(line).toMatch(/chat-tool-row__time">[^<]*04[^<]*05/)
    expect(line).not.toContain('data-timeline-activity-kind')
  })

  it('leaves out what the look leaves out', () => {
    const line = html({ ...LOG, line: ['words', 'count', 'state'] })
    expect(line).toContain('>4 results<')
    expect(line).not.toContain('1.2s')
    expect(line).not.toContain('chat-tool-row__time')
  })

  it('keeps two facts apart that something stands between', () => {
    const line = html({ ...LOG, line: ['took', 'words', 'count', 'state'] })
    order(line, '>1.2s<', 'List the files', '>4 results<')
  })

  it("is as it was with the console's own", () => {
    expect(html(null)).not.toContain('sr-only')
    order(
      html(null),
      'data-timeline-activity-kind',
      'List the files',
      '4 results · 1.2s',
      'chat-tool-row__status',
    )
  })

  it.each([
    ['Done', {}],
    ['Running', { running: true, output: undefined }],
    ['Failed', { output: { error: { message: 'x' } } }],
    ['No result', { output: undefined }],
  ])('says %s to a screen reader where its mark stands', (words, extra) => {
    order(html(LOG, extra), `sr-only">${words}<`, 'List the files')
  })

  it('says why a call failed, whatever the look', () => {
    const output = { error: { kind: 'x', message: 'The disk is full' } }
    const line = html({ ...LOG, line: ['words', 'state'] }, { output })
    expect(line).toContain('The disk is full')
    expect(line).toContain('data-status="error"')
  })

  // A look can't make a question to the person look like something else.
  it.each([
    ['an approval', { pendingApproval: true, output: undefined }, false],
    ['an answer', {}, true],
  ])("is the console's own while it waits for %s", (_, extra, waiting) => {
    const own = html(null, extra, waiting)
    expect(own).toContain('data-calls-own')
    expect(html(LOG, extra, waiting)).toBe(own)
  })
})
