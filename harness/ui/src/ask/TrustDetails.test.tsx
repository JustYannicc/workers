// @vitest-environment jsdom
import type { FunctionCallMessage, Host } from '@iii-dev/console-ui'
import { act, type ReactNode } from 'react'
import { createRoot } from 'react-dom/client'
import { renderToStaticMarkup } from 'react-dom/server'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

vi.mock('@iii-dev/console-ui', () => {
  const Plain = ({ children }: { children?: ReactNode }) => <span>{children}</span>
  return {
    Badge: Plain,
    Button: Plain,
    Checkbox: ({ label }: { label?: ReactNode }) => <span>{label}</span>,
    Input: () => null,
  }
})

import { trustView } from '../lib/trust'
import { createAskRenderer } from '.'
import { TrustDetails, TrustWarnings } from './TrustDetails'

/** What Claude Code's worker sends for a project cloned just now. */
const claude = {
  v: 2,
  path: '/home/ada/work/shop/web',
  display: '~/work/shop/web',
  counts_for: {
    path: '/home/ada/work/shop',
    display: '~/work/shop',
    kind: 'git_project',
    note: 'Also counts for plain folders inside it.',
  },
  found: [
    { file: '.claude/settings.json', what: '2 hooks, 3 tools allowed without asking' },
    { file: '.mcp.json', what: '1 MCP server: docs' },
    { file: 'CLAUDE.md', what: 'instructions for Claude' },
  ],
  found_more: 4,
  risk: {
    level: 'high',
    marks: [
      { mark: 'folder_trust', tone: 'caution', text: 'Trusting lets Claude Code run what this folder sets up.' },
      { mark: 'fresh_clone', tone: 'danger', text: 'New here: cloned from github.com/acme/shop within the hour.' },
    ],
  },
}

beforeEach(() => vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true))
afterEach(() => vi.unstubAllGlobals())

it('puts the danger first, then what the answer is for and what was found', () => {
  expect(trustView(claude)).toEqual({
    marks: [
      { danger: true, text: 'New here: cloned from github.com/acme/shop within the hour.' },
      { danger: false, text: 'Trusting lets Claude Code run what this folder sets up.' },
    ],
    countsFor: 'Trusting counts for the whole project: ~/work/shop. Also counts for plain folders inside it.',
    found: claude.found,
    more: 4,
  })
})

it.each([
  ['main_project', 'Trusting counts for the project this worktree belongs to: ~/work/shop.'],
  ['folder', 'Trusting counts for ~/work/shop.'],
  ['a kind from later', 'Trusting counts for ~/work/shop.'],
])('says what a %s answer is for', (kind, said) => {
  const counts_for = { path: '/home/ada/work/shop', display: '~/work/shop', kind }
  expect(trustView({ ...claude, counts_for })?.countsFor).toBe(said)
})

it('has only the note where the answer is for the chat’s own folder', () => {
  const own = { ...claude.counts_for, path: claude.path, kind: 'folder' }
  expect(trustView({ ...claude, counts_for: own })?.countsFor).toBe('Also counts for plain folders inside it.')
  expect(trustView({ ...claude, counts_for: { ...own, note: undefined } })?.countsFor).toBeUndefined()
})

it('shows nothing for another card, an older worker or parts it cannot read', () => {
  for (const trust of [
    undefined,
    null,
    'x',
    {},
    { found: 'x', risk: { marks: [null, { tone: 'danger' }] }, found_more: -1 },
  ]) {
    expect(renderToStaticMarkup(<TrustDetails trust={trust} />)).toBe('')
    expect(renderToStaticMarkup(<TrustWarnings trust={trust} />)).toBe('')
  }
})

it('keeps the worker’s words plain text', () => {
  const found = [{ file: '<img src=x>', what: '**2 hooks** https://example.com' }]
  const html = renderToStaticMarkup(<TrustDetails trust={{ found }} />)
  expect(html).toContain('&lt;img src=x&gt;')
  expect(html).toContain('**2 hooks** https://example.com')
  expect(html).not.toContain('<a')
})

it('folds a long list, never a warning, and says how many are missing', async () => {
  expect(renderToStaticMarkup(<TrustDetails trust={{ found_more: 4 }} />)).toContain('4 not listed')
  const found = Array.from({ length: 6 }, (_, index) => ({ file: `hook-${index}`, what: '' }))
  const marks = Array.from({ length: 6 }, (_, index) => ({ tone: 'caution', text: `mark ${index}` }))
  const host = document.createElement('div')
  const root = createRoot(host)
  await act(async () =>
    root.render(
      <>
        <TrustDetails trust={{ ...claude, found, risk: { marks } }} />
        <TrustWarnings trust={{ ...claude, found, risk: { marks } }} />
      </>,
    ),
  )
  expect(host.textContent).toContain('mark 5')
  expect(host.textContent).not.toContain('hook-4')
  const button = host.querySelector('button')
  expect(button?.textContent).toBe('Show 2 more')
  expect(host.textContent).toContain('and 4 more, not listed')
  await act(async () => button?.click())
  expect(host.textContent).toContain('hook-5')
  await act(async () => root.unmount())
})

// Prevents: a warning that has scrolled away above the choices of a tall card.
it('says what comes with the folder before the question, and warns right above Send', async () => {
  const question = { header: 'Folder', question: 'Do you trust this folder?', options: [{ label: 'Trust folder' }] }
  const entry = { session_id: 's1', question_id: 'q1', state: 'open', trust: claude }
  const iii = {
    browserId: 'tab',
    call: async (id: string) => (id === 'harness::ask::list' ? { entries: [entry] } : null),
    on: () => () => {},
    observe: () => () => {},
  }
  const details = {
    status: 'awaiting_answer',
    question_id: 'q1',
    session_id: 's1',
    turn_id: 't1',
    questions: [question],
  }
  const message = { functionId: 'harness::ask', output: { content: [], details } } as unknown as FunctionCallMessage
  const host = document.createElement('div')
  const root = createRoot(host)
  await act(async () => root.render(createAskRenderer({ iii } as unknown as Host).tryRender?.(message)))
  const text = host.textContent ?? ''
  expect(text).toContain('New here: cloned from github.com/acme/shop within the hour.')
  expect(text.indexOf('Comes with it')).toBeLessThan(text.indexOf('Do you trust'))
  expect(text.indexOf('Trust folder')).toBeLessThan(text.indexOf('New here'))
  expect(text.indexOf('New here')).toBeLessThan(text.indexOf('Send'))
  await act(async () => root.unmount())
})
