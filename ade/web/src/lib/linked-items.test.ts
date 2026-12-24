import { describe, expect, it } from 'vitest'
import {
  githubPullRequest,
  githubPullRequestId,
  isPageOf,
  linkAddress,
  linkErrorText,
  linkedItems,
} from './linked-items'

const pr = {
  id: 'pull_request:github.com/acme/shop#482',
  kind: 'pull_request',
  provider: 'github',
  host: 'github.com',
  scope: 'Acme/Shop',
  key: '482',
  label: '#482',
  url: 'https://github.com/Acme/Shop/pull/482',
  source: 'manual',
  linked_at_ms: 1,
}
const read = (...items: unknown[]) =>
  linkedItems({ sessionMetadata: { linked_items: items } })

describe('linkedItems', () => {
  it('reads what the harness stored and skips what it cannot', () => {
    const ticket = {
      id: 'issue:kanban#kan-5',
      kind: 'issue',
      provider: 'kanban',
      key: 'KAN-5',
      state: { category: 'open', name: 'In review' },
    }
    const items = read(pr, null, { id: 'x' }, ticket)
    expect(items.map((item) => item.label)).toEqual(['#482', 'KAN-5'])
    expect(items[1].state).toEqual({ category: 'open', name: 'In review' })
    expect(linkedItems({ sessionMetadata: { linked_items: 'x' } })).toEqual([])
    expect(linkedItems(null)).toEqual([])
  })

  it('reads the stack of a pull request, and none that makes no sense', () => {
    const stack = { id: 'acme/shop:till', size: 3, position: 2 }
    expect(read({ ...pr, stack })[0].stack).toEqual(stack)
    for (const broken of [null, 'x', { size: 3 }, { id: 'a', size: 0 }]) {
      expect(read({ ...pr, stack: broken })[0].stack).toBeUndefined()
    }
  })

  it('never opens anything but a web page', () => {
    expect(read({ ...pr, url: 'javascript:alert(1)' })[0].url).toBeUndefined()
  })
})

describe('github pull requests', () => {
  it('are the ones gh can read, under the id the harness gives them', () => {
    const [item] = read(pr)
    const ref = githubPullRequest(item)
    expect(ref).toMatchObject({ repo: 'acme/shop', number: 482 })
    expect(ref && githubPullRequestId(ref)).toBe(item.id)
    for (const other of [
      { ...pr, host: 'gitlab.com' },
      { ...pr, kind: 'issue' },
    ]) {
      expect(githubPullRequest(read(other)[0])).toBeNull()
    }
  })
})

it('knows the pages of an item, and not those of its neighbours', () => {
  const [item] = read(pr)
  for (const page of ['', '/files', '#issue-1', '?w=1']) {
    expect(isPageOf(item, `https://github.com/acme/shop/pull/482${page}`)).toBe(
      true,
    )
  }
  expect(isPageOf(item, 'https://github.com/acme/shop/pull/4821')).toBe(false)
  expect(isPageOf({ ...item, url: undefined }, 'https://x.example')).toBe(false)
})

describe('linkAddress', () => {
  it('takes an address, or a number of the folder’s repository', () => {
    const url = 'https://gitlab.com/acme/shop/-/issues/2'
    expect(linkAddress(` ${url} `, null)).toBe(url)
    for (const typed of ['482', '#482']) {
      expect(linkAddress(typed, 'acme/shop')).toBe(
        'https://github.com/acme/shop/pull/482',
      )
      expect(linkAddress(typed, null)).toBeNull()
    }
    for (const typed of ['', '#0', 'the till', 'javascript:alert(1)']) {
      expect(linkAddress(typed, 'acme/shop')).toBeNull()
    }
  })
})

it('an error reads without its code', () => {
  const error = new Error('handler error: harness/invalid_request: Say which')
  expect(linkErrorText(error)).toBe('Say which')
  expect(linkErrorText('offline')).toBe('offline')
})
