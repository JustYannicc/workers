// @vitest-environment jsdom

import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act as settle, useRef } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { act, answerWith, HEAD, NEWER } from './detail.fixtures'
import { REVIEW } from './drafts'
import {
  changeDrafts,
  type DraftComment,
  draftsKey,
  dropComments,
  readDrafts,
  setAnswer,
} from './files/review-drafts'
import { ItemActionsProvider } from './item-actions'
import { ReviewForm } from './ReviewForm'

const calls = vi.hoisted(() => ({ runAction: vi.fn() }))
vi.mock('../api/calls', async (original) => ({
  ...(await original<typeof import('../api/calls')>()),
  ...calls,
}))

const answer = answerWith({
  can: [
    act('review', {
      choices: [{ id: 'comment', name: 'Comment' }],
      needs: [
        {
          field: 'event',
          name: 'Verdict',
          required: true,
          values: ['comment'],
        },
        {
          field: 'comments',
          name: 'Comments',
          required: false,
          of: 'line_comments',
        },
      ],
    }),
  ],
})
const KEY = draftsKey('made-up', answer.item.id)
const draft = (id: string, head_sha = HEAD): DraftComment => ({
  id,
  body: id,
  on: { path: 'a.ts', new_line: 1, head_sha },
})
function Form() {
  const textarea = useRef<HTMLTextAreaElement>(null)
  return <ReviewForm textarea={textarea} onSent={() => {}} />
}

let root: Root
beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  localStorage.clear()
  calls.runAction.mockReset().mockResolvedValue({})
  root = createRoot(document.body.appendChild(document.createElement('div')))
  changeDrafts(KEY, (drafts) => ({
    ...drafts,
    comments: [draft('one'), draft('two'), draft('old', NEWER)],
  }))
  await settle(async () =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <ItemActionsProvider
          worker="made-up"
          answer={answer}
          latest={answer}
          service="Harbor"
          me="mira"
          moved={null}
          readAgain={async () => answer}
        >
          <Form />
        </ItemActionsProvider>
      </QueryClientProvider>,
    ),
  )
})
afterEach(async () => {
  await settle(async () => root.unmount())
  document.body.replaceChildren()
  vi.unstubAllGlobals()
})
const send = () =>
  settle(async () =>
    document.querySelector<HTMLElement>('[type=submit]')?.click(),
  )
const bodies = () =>
  calls.runAction.mock.calls.map(([, { comments }]) =>
    comments.map(({ body }: DraftComment) => body),
  )

it('leaves what was written on another commit, and says so', async () => {
  expect(document.body.textContent).toContain('1 was written on an earlier')
  await send()
  expect(bodies()).toEqual([['one', 'two']])
  expect(readDrafts(KEY).comments.map(({ id }) => id)).toEqual(['old'])
})

/** Another window has the lock first, and sends some of them. */
const otherWindowSends = (ids: string[]) =>
  vi.stubGlobal('navigator', {
    ...navigator,
    locks: {
      request: async (
        _: string,
        __: object,
        work: (lock: object) => Promise<boolean>,
      ) => {
        dropComments(KEY, ids)
        return work({})
      },
    },
  })

it('doesn’t send again what another window has just sent', async () => {
  otherWindowSends(['one'])
  await send()
  expect(bodies()).toEqual([['two']])
})

it('doesn’t approve without the comments another window has sent', async () => {
  await settle(async () => setAnswer(KEY, REVIEW, 'Good'))
  otherWindowSends(['one', 'two'])
  await send()
  expect(calls.runAction).not.toHaveBeenCalled()
  expect(readDrafts(KEY).answers[REVIEW]).toBe('Good')
})

it('sends nothing when nothing is left', async () => {
  otherWindowSends(['one', 'two'])
  await send()
  expect(calls.runAction).not.toHaveBeenCalled()
})
