import { describe, expect, it } from 'vitest'
import {
  familyOf,
  type LimitWindowReading,
  paceOf,
  parseFamilies,
  readingNote,
  timeLeft,
  windowNote,
  windowSpoken,
} from './account-limits'
import type { TimeStyle } from './claude-accounts-words'

const HOUR = 3_600_000
const now = Date.parse('2026-12-25T12:00:00Z')
const style: TimeStyle = { now, timeZone: 'UTC', locale: 'en-US', hour24: true }

const answer = {
  contract: 1,
  harnesses: [
    {
      id: 'codex',
      name: 'Codex',
      runs: ['openai-codex', 'acp-codex'],
      default: 'a',
      accounts: [
        {
          id: 'a',
          name: 'Studio',
          usage: {
            as_of_ms: now - 10 * 60_000,
            plan: 'Pro',
            windows: [
              {
                kind: 'five_hour',
                used_percent: 62.4,
                resets_at_ms: now + HOUR,
              },
              {
                kind: 'week',
                model: 'Opus',
                used_percent: 10,
                resets_at_ms: null,
              },
              { kind: 'month', used_percent: 1 },
              { kind: 'week' },
            ],
          },
        },
        { id: 'b', name: 'New', usage: null },
      ],
    },
    { id: 'antigravity', runs: ['antigravity'], accounts: [] },
  ],
}

const window = (patch: Partial<LimitWindowReading>): LimitWindowReading => ({
  kind: 'five_hour',
  label: '5 hours',
  usedPercent: 50,
  resetsAtMs: now + HOUR,
  resetSinceRead: false,
  ...patch,
})

describe('parseFamilies', () => {
  const [codex] = parseFamilies(answer)
  it('keeps what it can read, and makes up no figure', () => {
    expect(codex.accounts[0].plan).toBe('Pro')
    expect(codex.accounts[0].usage?.windows.map((w) => w.label)).toEqual([
      '5 hours',
      'This week · Opus',
    ])
    expect(codex.accounts[1].usage).toBeNull()
    for (const other of [null, {}, { harnesses: 'x' }, { harnesses: [null] }])
      expect(parseFamilies(other)).toEqual([])
  })

  it('finds the accounts a chat runs on, by harness or by provider', () => {
    const families = parseFamilies(answer)
    expect(familyOf(families, 'acp-codex')?.id).toBe('codex')
    expect(familyOf(families, 'openai-codex')?.id).toBe('codex')
    expect(familyOf(families, 'openai')).toBeNull()
    expect(familyOf(families, 'antigravity')).toBeNull()
    expect(familyOf(families, undefined)).toBeNull()
  })
})

describe('a window', () => {
  it('says whether it is used faster than the time passes', () => {
    // Four of five hours have passed.
    expect(timeLeft(window({}), now)).toBe(20)
    expect(paceOf(window({ usedPercent: 95 }), now)).toBe('ahead')
    expect(paceOf(window({ usedPercent: 78 }), now)).toBe('on')
    expect(paceOf(window({ usedPercent: 20 }), now)).toBe('under')
    for (const unknown of [{ resetsAtMs: null }, { resetSinceRead: true }])
      expect(paceOf(window(unknown), now)).toBeNull()
  })

  it('is one sentence for whoever hears it', () => {
    expect(windowSpoken(window({}), style)).toBe(
      '5 hours: 50% used, 20% of the time left, Resets 13:00',
    )
    expect(windowNote(window({ resetSinceRead: true }), style)).toBe(
      'Reset since the last reading',
    )
    expect(windowNote(window({ resetsAtMs: null }), style)).toBeNull()
  })
})

describe('readingNote', () => {
  const note = (minutes: number, more = {}) =>
    readingNote(
      {
        id: 'a',
        name: 'A',
        plan: null,
        usage: {
          asOfMs: now - minutes * 60_000,
          windows: [window({})],
          error: null,
          ...more,
        },
      },
      style,
    )
  it('says how old the figures are, and never 0 % for none', () => {
    expect(note(1)).toBeNull()
    expect(note(10)).toBe('Read 10 minutes ago.')
    expect(note(70)).toBe('Read an hour ago.')
    expect(note(300)).toBe('Read 5 hours ago.')
    expect(note(5 * 1440)).toBe('Read 5 days ago.')
    expect(note(10, { error: 'timeout' })).toBe(
      'Couldn’t be read just now; these are from 10 minutes ago.',
    )
    expect(note(0, { windows: [] })).toMatch(/^Unknown/)
    const none = { id: 'b', name: 'B', plan: null, usage: null }
    expect(readingNote(none, style)).toMatch(/^Unknown/)
  })
})
