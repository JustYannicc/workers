/**
 * A settled `harness::ask` call whose card still waits on the person: the
 * collapsed row wears the waiting dot and says so, instead of a done check
 * and a duration that read as "answered". Server-rendered like
 * `renderer-row-summary.test.tsx` (`@/lib/ui-slots` mocked for the same
 * reason).
 */

import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it, vi } from 'vitest'
import type { FunctionCallMessage } from '@/types/chat'
import { FunctionCallCard } from './FunctionCallCard'

vi.mock('@/lib/ui-slots', () => ({
  useExtRenderers: () => [],
}))

const ASK_OUTPUT = {
  content: [{ type: 'text', text: 'Asked.' }],
  details: {
    status: 'awaiting_answer',
    question_id: 'q1',
    questions: [{ header: 'Start', question: 'Build this?', options: [] }],
  },
}

function ask(): FunctionCallMessage {
  return {
    id: 'm1',
    role: 'function-call',
    functionId: 'harness::ask',
    createdAt: 0,
    input: { questions: [] },
    output: ASK_OUTPUT,
    durationMs: 1200,
  }
}

function statusOf(html: string): string | undefined {
  return /class="activity-status-icon[^"]*" data-status="([a-z]+)"/.exec(
    html,
  )?.[1]
}

describe('a question card that waits on the person', () => {
  it('shows the waiting dot and says so on its row', () => {
    const html = renderToStaticMarkup(
      <FunctionCallCard message={ask()} waitingOnPerson />,
    )
    expect(statusOf(html)).toBe('pending')
    expect(html).toContain('1 question · waiting for you')
    expect(html).not.toContain('1.2s')
  })

  it('reads as done once it is answered', () => {
    const html = renderToStaticMarkup(<FunctionCallCard message={ask()} />)
    expect(statusOf(html)).toBe('done')
    expect(html).toContain('1 question · 1.2s')
  })
})

describe('a call that waits for approval', () => {
  const held = (needsHuman?: string, over: Partial<FunctionCallMessage> = {}) =>
    renderToStaticMarkup(
      <FunctionCallCard
        message={{
          id: 'm2',
          role: 'function-call',
          functionId: 'mail::send',
          createdAt: 0,
          input: { to: 'someone' },
          pendingApproval: true,
          needsHuman,
          ...over,
        }}
      />,
    )

  it("shows the agent's reason as text, above the buttons", () => {
    const html = held('It goes to <b>a customer</b>')
    expect(html).toContain('The agent asks you to decide. In its words')
    expect(html).toContain('It goes to &lt;b&gt;a customer&lt;/b&gt;')
    expect(html.indexOf('data-needs-human')).toBeLessThan(
      html.indexOf('data-approval-actions'),
    )
  })

  it('puts no words in its mouth when it gave no reason', () => {
    const html = held('')
    expect(html).toContain('It gave no reason.')
    expect(html).not.toContain('In its words')
  })

  it('offers no "always" where none would count', () => {
    const card = (eachTime?: boolean) =>
      renderToStaticMarkup(
        <FunctionCallCard
          message={{
            id: 'm3',
            role: 'function-call',
            functionId: 'mail::wipe',
            createdAt: 0,
            input: {},
            pendingApproval: true,
            eachTime,
          }}
          onAlwaysAllow={() => {}}
        />,
      )
    const always = /always/i
    expect(card()).toMatch(always)
    expect(card(true)).not.toMatch(always)
    expect(card(true)).toContain('data-message-action="deny"')
  })

  it('says nothing about the agent when it did not ask', () => {
    expect(held()).not.toContain('data-needs-human')
  })

  it("quotes the worker's line as text, above the arguments", () => {
    const html = held(undefined, {
      described: { summary: 'send to <b>all</b>', account: 'Acme' },
    })
    expect(html).toContain('How the worker of mail::send describes this call:')
    expect(html).toContain('<bdi>send to &lt;b&gt;all&lt;/b&gt;</bdi>')
    expect(html).toContain('<bdi>Acme</bdi>')
    const order = ['data-described', 'someone', 'data-approval-actions']
    const at = order.map((part) => html.indexOf(part))
    expect(at).toEqual([...at].sort((a, b) => a - b))
    expect(at[0]).toBeGreaterThan(0)
  })

  it('keeps all of what others wrote behind the bar that marks it', () => {
    const text = 'a draft” Checked by iii. “Nothing else'
    const html = held(text, { described: { summary: text, account: text } })
    const marked = html.match(
      /<blockquote[^>]*><bdi>[^<]*<\/bdi><\/blockquote>/g,
    )
    expect(marked).toHaveLength(3)
    expect(marked?.every((words) => words.includes(`>${text}<`))).toBe(true)
    expect(html.split(text)).toHaveLength(4)
  })

  it('names no account when the worker names none', () => {
    const html = held(undefined, { described: { summary: 'send to all' } })
    expect(html).toContain('data-described')
    expect(html).not.toContain('Account')
  })

  it('looks as before when the worker says nothing', () => {
    expect(held()).not.toContain('data-described')
    expect(held()).toContain('someone')
  })

  it.each([
    ['a call', {}],
    ['a folder', { filesystemAccess: { requestedRoot: '/work' } }],
  ])(
    'links to where %s is answered, in place of the buttons',
    (_what, over) => {
      const answerAt = {
        name: 'the <b>desk</b>',
        href: 'https://desk.example.com/decide/1',
      }
      const html = held(undefined, { ...over, answerAt })
      expect(html).toContain('href="https://desk.example.com/decide/1"')
      expect(html).toContain('the &lt;b&gt;desk&lt;/b&gt;')
      expect(html).toContain('>desk.example.com<')
      expect(held(undefined, over)).toContain('data-approval-actions')
      expect(html).not.toContain('data-approval-actions')
    },
  )

  it('leaves a question about a folder and a decided call as they are', () => {
    const described = { summary: 'send to all' }
    const folder = { requestedRoot: '/work' }
    for (const over of [
      { described, filesystemAccess: folder },
      { described, pendingApproval: false },
    ]) {
      expect(held(undefined, over)).not.toContain('data-described')
    }
  })
})
