// @vitest-environment jsdom
import { act } from 'react'
import { afterEach, expect, it, vi } from 'vitest'
import type { ItemAction, Talk } from '../../types'
import { REVIEW as SUMMARY } from '../drafts'
import { alone } from '../writes'
import {
  action,
  answerAt,
  button,
  COMMENT,
  calls,
  commentOn,
  file,
  part,
  place,
  press,
  REVIEW,
  reload,
  settle,
  show,
  write,
} from './files-tab.fixtures'
import { draftsKey, readDrafts, setAnswer } from './review-drafts'

const KEY = draftsKey('made-up', answerAt('aaa').item.id)
const STORE = 'iii::items-review-drafts'

/** What a screen reader says about a button beside its name. */
const reasonOf = (name: string | RegExp) =>
  document.getElementById(button(name).getAttribute('aria-describedby') ?? '')
    ?.textContent
const thread = (more: Partial<Talk> = {}): Talk => ({
  id: 't1',
  at: '2026-12-01T00:00:00Z',
  kind: 'thread',
  body: { markup: 'markdown', value: 'Is this right?' },
  on: { path: 'a.ts', new_line: 2, head_sha: 'aaa' },
  resolved: false,
  can: [action('comment'), action('resolve')],
  ...more,
})
/** The browser's locks, with what another window does before this one's turn. */
const lockAfter = (other: () => void, free = true) =>
  vi.stubGlobal('navigator', {
    userAgent: navigator.userAgent,
    platform: navigator.platform,
    locks: {
      request: async (
        _: string,
        __: object,
        work: (lock: unknown) => unknown,
      ) => {
        other()
        return work(free ? {} : null)
      },
    },
  })
/** Another window's change, before this one has heard of it. */
const elsewhere = (
  change: (drafts: ReturnType<typeof readDrafts>) => unknown,
) => {
  const all = JSON.parse(localStorage.getItem(STORE) ?? '{}')
  localStorage.setItem(
    STORE,
    JSON.stringify({ ...all, [KEY]: change(all[KEY]) }),
  )
}
const held = () => {
  let end = () => {}
  const wait = new Promise<void>((resolve) => {
    end = resolve
  })
  return { wait, end: () => act(async () => end()) }
}

afterEach(() => vi.unstubAllGlobals())

it('sends nothing while another write of the item is under way', async () => {
  calls.callWorker.mockResolvedValue(
    part([file('a.ts')], { threads: [thread()] }),
  )
  await show(answerAt('aaa'))
  await commentOn('a.ts', 3, 'Why?')
  await press('Finish review')
  const other = held()
  let ended: Promise<boolean> | undefined
  await act(async () => {
    ended = alone(KEY, action('close'), () => other.wait)
  })
  for (const name of ['Send 1 comment', 'Resolve']) {
    expect(button(name).hasAttribute('disabled')).toBe(true)
    expect(reasonOf(name)).toBe('Something is still being sent.')
  }
  await other.end()
  await ended
  expect(button('Send 1 comment').hasAttribute('disabled')).toBe(false)
})

it('says that nothing was sent when another window is sending', async () => {
  calls.callWorker.mockResolvedValue(part([file('a.ts')]))
  await show(answerAt('aaa'))
  await commentOn('a.ts', 2, 'Why?')
  await press('Finish review')
  lockAfter(() => {}, false)
  await press('Send 1 comment')
  expect(calls.runAction).not.toHaveBeenCalled()
  expect(place.textContent).toContain(
    'Something else is still being sent. Nothing was sent.',
  )
  expect(place.textContent).toContain('1 comment not sent')
})

it('doesn’t send again what another window has sent meanwhile', async () => {
  calls.callWorker.mockResolvedValue(part([file('a.ts')]))
  await show(answerAt('aaa', [COMMENT]))
  await commentOn('a.ts', 2, 'First')
  await commentOn('a.ts', 3, 'Second')
  await press('Finish review')
  lockAfter(() =>
    elsewhere((drafts) => ({ ...drafts, comments: drafts.comments.slice(1) })),
  )
  await press('Send 2 comments')
  expect(calls.runAction).toHaveBeenCalledTimes(1)
  expect(calls.runAction.mock.calls[0][1]).toMatchObject({ text: 'Second' })
  expect(place.textContent).toContain('1 comment sent.')
})

it('doesn’t post an answer again that another window has posted', async () => {
  calls.callWorker.mockResolvedValue(
    part([file('a.ts')], { threads: [thread()] }),
  )
  await show(answerAt('aaa'))
  await press('Answer')
  await write('It is')
  lockAfter(() => elsewhere((drafts) => ({ ...drafts, answers: {} })))
  await press('Answer')
  expect(calls.runAction).not.toHaveBeenCalled()
  expect(place.textContent).toContain('sent or changed in another window')
})

it('keeps what is written on while the review is on its way', async () => {
  calls.callWorker.mockResolvedValue(part([file('a.ts')]))
  await show(answerAt('aaa'))
  await commentOn('a.ts', 2, 'Why?')
  await press('Finish review')
  await write('Good')
  const sending = held()
  calls.runAction.mockReturnValueOnce(sending.wait)
  await press('Send 1 comment')
  expect(calls.runAction.mock.calls[0][1]).toMatchObject({ body: 'Good' })
  await write('Good, but')
  await sending.end()
  await settle()
  expect(place.textContent).toContain('1 comment sent.')
  expect(readDrafts(KEY).answers[SUMMARY]).toBe('Good, but')
})

it('clears the summary that was sent', async () => {
  calls.callWorker.mockResolvedValue(part([file('a.ts')]))
  await show(answerAt('aaa'))
  await commentOn('a.ts', 2, 'Why?')
  await act(async () => setAnswer(KEY, SUMMARY, 'Good '))
  await press('Finish review')
  await press('Send 1 comment')
  expect(calls.runAction.mock.calls[0][1]).toMatchObject({ body: 'Good' })
  expect(readDrafts(KEY).answers[SUMMARY]).toBeUndefined()
})

it('leaves a line comment there on Escape once something is written', async () => {
  calls.callWorker.mockResolvedValue(part([file('a.ts')]))
  await show(answerAt('aaa'))
  const box = () => place.querySelector('textarea')
  const pressEscape = () =>
    act(async () => {
      box()?.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }),
      )
    })
  await act(async () => calls.comment('a.ts', 2))
  await write('Half a sen')
  expect(document.activeElement).toBe(box())
  await pressEscape()
  expect(box()?.value).toBe('Half a sen')
  expect(document.activeElement).not.toBe(box())
  await write('')
  await pressEscape()
  expect(box()).toBeNull()
})

it('sends the new comments only, and the old one once it is placed again', async () => {
  calls.callWorker.mockResolvedValue(part([file('a.ts')]))
  await show(answerAt('aaa'))
  await commentOn('a.ts', 2, 'Same line')
  await commentOn('a.ts', 3, 'Other line')
  await reload()
  calls.callWorker.mockResolvedValue(
    part([file('a.ts', { patch: '@@ -1,2 +1,3 @@\n one\n+two\n four' })], {
      head_sha: 'bbb',
    }),
  )
  await show(answerAt('bbb'))
  await press('Finish review')
  expect(place.textContent).toContain(
    '2 comments written on an earlier commit are left out.',
  )
  expect(() => button(/^Send/)).toThrow()

  // Only the one whose line still says the same can go there again.
  const again = [
    ...place.querySelectorAll('section[aria-label] button'),
  ].filter(({ textContent }) => textContent === 'Place it on the same line')
  expect(again).toHaveLength(1)
  await act(async () => (again[0] as HTMLElement).click())
  expect(place.textContent).toContain(
    '1 comment written on an earlier commit is left out.',
  )
  await press('Send 1 comment')
  expect(calls.runAction.mock.calls[0]).toEqual([
    REVIEW,
    {
      comments: [
        {
          on: { path: 'a.ts', head_sha: 'bbb', version: 'v1', new_line: 2 },
          body: 'Same line',
        },
      ],
    },
  ])
  expect(readDrafts(KEY).comments.map(({ body }) => body)).toEqual([
    'Other line',
  ])
})

it('leads the links in a conversation to the service', async () => {
  const body = { markup: 'markdown', value: '[The plan](../plan.md)' }
  calls.callWorker.mockResolvedValue(
    part([file('a.ts')], { threads: [thread({ body })] }),
  )
  await show(answerAt('aaa'))
  const link = [...place.querySelectorAll('a')].find(
    ({ textContent }) => textContent === 'The plan',
  )
  expect(link?.href).toBe('https://git.example.com/pier/plan.md')
})

it('says why something can’t be pressed, also to a screen reader', async () => {
  const blocked = (name: string, more: Partial<ItemAction> = {}) =>
    action(name, { blocked: { why: `No ${name} here` }, ...more })
  calls.callWorker.mockResolvedValue(
    part([file('a.ts', { can: [blocked('view_file')] })], {
      threads: [thread({ can: [blocked('comment'), blocked('resolve')] })],
    }),
  )
  await show(answerAt('aaa'))
  expect(reasonOf('Resolve')).toBe('No resolve here')
  expect(reasonOf('Answer')).toBe('No comment here')
  const tick = place.querySelector('[role=checkbox]')
  expect(
    document.getElementById(tick?.getAttribute('aria-describedby') ?? '')
      ?.textContent,
  ).toBe('No view_file here')
})
