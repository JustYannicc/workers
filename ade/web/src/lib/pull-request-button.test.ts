import { describe, expect, it } from 'vitest'
import type { PullRequestRow } from './chat-aside'
import {
  builtOn,
  type MergeFacts,
  mergeBlocked,
  pullRequestButton,
} from './pull-request-button'

const facts = (over: Partial<MergeFacts> = {}): MergeFacts => ({
  mergeable: 'MERGEABLE',
  status: 'CLEAN',
  review: '',
  base: 'main',
  head: 'c0ffee',
  ...over,
})
const row = (over: Partial<PullRequestRow> = {}): PullRequestRow => ({
  repo: 'o/r',
  number: 9,
  url: 'https://github.com/o/r/pull/9',
  title: 'Till',
  state: 'open',
  checks: 'pass',
  counts: null,
  additions: null,
  deletions: null,
  autoMerge: false,
  headRefName: 'fix/till',
  mentioned: false,
  merge: facts(),
  ...over,
})
const button = (over: Partial<PullRequestRow> = {}, autoFix = false) =>
  pullRequestButton(row(over), { autoFix })
const conflict = facts({ mergeable: 'CONFLICTING', status: 'DIRTY' })

describe('the one button', () => {
  it('is for conflicts first, then a draft, failing checks and the merge', () => {
    const worst = { state: 'draft', checks: 'fail' } as const
    expect(button({ ...worst, merge: conflict })).toEqual({ kind: 'resolve' })
    expect(button(worst)).toEqual({ kind: 'ready' })
    expect(button({ checks: 'fail' })).toEqual({ kind: 'fix' })
    expect(button()).toEqual({ kind: 'merge', blocked: null })
    // No check at all is no obstacle; the question says that none ran.
    expect(button({ checks: null })).toEqual({ kind: 'merge', blocked: null })
  })

  it('is not there while checks run, and for one that is over', () => {
    expect(button({ checks: 'pending' })).toBeNull()
    expect(button({ state: 'merged' })).toBeNull()
    expect(button({ state: 'closed', merge: conflict })).toBeNull()
  })

  it('offers no merge while nobody knows whether it can be, or it comes by itself', () => {
    expect(button({ merge: facts({ mergeable: 'UNKNOWN' }) })).toBeNull()
    expect(button({ merge: facts({ status: 'UNKNOWN' }) })).toBeNull()
    expect(button({ autoMerge: true })).toBeNull()
  })

  it('is not there when the last read failed', () => {
    for (const over of [{}, { checks: 'fail' }, { merge: conflict }] as const) {
      expect(button({ ...over, checksRead: false })).toBeNull()
      expect(button({ ...over, merge: undefined })).toBeNull()
    }
  })

  it('leaves to Auto-fix what Auto-fix does', () => {
    expect(button({ checks: 'fail' }, true)).toEqual({ kind: 'auto-fix' })
    expect(button({ merge: conflict }, true)).toEqual({ kind: 'auto-fix' })
    expect(button({ state: 'draft' }, true)).toEqual({ kind: 'ready' })
    expect(button({}, true)).toEqual({ kind: 'merge', blocked: null })
  })
})

describe('what is in the way of a merge', () => {
  it.each([
    [{ status: 'BLOCKED', review: 'REVIEW_REQUIRED' }, 'A review is missing.'],
    [{ status: 'BLOCKED', review: 'CHANGES_REQUESTED' }, 'asked for changes'],
    [{ status: 'BLOCKED', review: 'APPROVED' }, 'this account may not merge'],
    [{ status: 'BEHIND' }, 'behind main'],
  ])('%o', (over, words) => {
    expect(mergeBlocked(facts(over))).toContain(words)
  })

  it('is nothing for checks that are not required', () => {
    expect(mergeBlocked(facts({ status: 'UNSTABLE' }))).toBeNull()
  })

  it('is the pull request it is built on', () => {
    const top = row({ merge: facts({ base: 'step-1' }) })
    const below = row({ number: 8, headRefName: 'step-1' })
    expect(builtOn(top, [top, below])).toBe(8)
    expect(builtOn(top, [top, { ...below, state: 'merged' }])).toBeUndefined()
    expect(builtOn(top, [top, { ...below, repo: 'o/other' }])).toBeUndefined()
    expect(pullRequestButton(top, { autoFix: false, onTopOf: 8 })).toEqual({
      kind: 'merge',
      blocked: 'It builds on #8, which has to go in first.',
    })
  })
})
