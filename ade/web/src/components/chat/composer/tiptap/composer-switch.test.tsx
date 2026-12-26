// @vitest-environment jsdom
import { act } from 'react'
import { beforeAll, beforeEach, expect, it, vi } from 'vitest'
import { type ComposerChoice, saveComposerChoice } from '@/lib/composer-choice'

/** Another composer picked in the settings while a chat is open. */

const mocks = vi.hoisted(() => ({
  ctx: null as Record<string, unknown> | null,
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    call: async (fn: string, { name, mime }: Record<string, string>) =>
      fn === 'session::put-attachment'
        ? {
            block: {
              type: 'file',
              attachment_id: `a_${name}`,
              name,
              mime,
              size: 1,
            },
          }
        : null,
  }),
}))
vi.mock('@/lib/attachments/prompt-clipboard', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  // The files of a copied prompt, on their way for as long as a test runs.
  promptClipboardEntries: () => new Promise(() => {}),
}))
vi.mock('@/lib/conversations-context', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useConversationsCtxOptional: () => mocks.ctx,
}))
vi.mock('../../ChatAside', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ChatAside: () => null,
}))
vi.mock('../../MessageList', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  MessageList: () => null,
}))

import {
  appended,
  arrives,
  ask,
  click,
  enter,
  field,
  settled,
  setUpTestChat,
  show,
  state,
  type,
} from '../../questions/chat-for-tests'

setUpTestChat(mocks)
// Loaded by the chat when it is needed; here no test waits for that.
beforeAll(() => import('./RichComposer'))
beforeEach(() => {
  const nowhere = new DOMRect()
  for (const prototype of [Range.prototype, Element.prototype]) {
    Object.assign(prototype, {
      getClientRects: () => [nowhere],
      getBoundingClientRect: () => nowhere,
    })
  }
})

const switchTo = async (choice: ComposerChoice) => {
  await act(async () => saveComposerChoice(choice))
  await settled()
  expect(field().matches('.composer-rich')).toBe(choice === 'rich')
}
/** Picks a file that is read from the disk once this is called. */
const pick = async (name: string) => {
  const input = document.querySelector<HTMLInputElement>('input[type=file]')
  let read = () => {}
  const reader = vi
    .spyOn(FileReader.prototype, 'readAsDataURL')
    .mockImplementation(function (this: FileReader) {
      read = () => {
        Object.defineProperty(this, 'result', {
          value: 'data:text/plain;base64,eA==',
        })
        this.onload?.({} as ProgressEvent<FileReader>)
      }
    })
  const file = new File(['x'], name, { type: 'text/plain' })
  Object.defineProperty(input, 'files', { configurable: true, value: [file] })
  await act(async () => {
    input?.dispatchEvent(new Event('change', { bubbles: true }))
  })
  reader.mockRestore()
  return async () => {
    await act(async () => read())
    await settled()
  }
}

it('a file still being read joins the message the next composer has', async () => {
  await show()
  const late = await pick('late.txt')
  await switchTo('rich')
  await (await pick('second.txt'))()
  await late()
  expect(state.files.map(({ name }) => name)).toEqual([
    'second.txt',
    'late.txt',
  ])
  expect(field().textContent).toContain('second.txt')
  expect(field().textContent).toContain('late.txt')
})

it('there and back is another box, too', async () => {
  await show()
  const late = await pick('late.txt')
  await switchTo('rich')
  await switchTo('classic')
  await (await pick('second.txt'))()
  await late()
  expect(state.files.map(({ name }) => name)).toEqual([
    'second.txt',
    'late.txt',
  ])
})

it('an answer goes on in the next composer, with a file that comes late', async () => {
  await show()
  await arrives(ask())
  await type('the old one')
  const late = await pick('late.txt')
  await switchTo('rich')
  expect(field().textContent).toContain('the old one')
  await (await pick('second.txt'))()
  await late()
  expect(field().textContent).toContain('the old one')
  expect(field().textContent).toContain('second.txt')
  expect(field().textContent).toContain('late.txt')
  expect(state.draft).toBe('half a thought')
})

it.each([
  ['is said not to be sent, in another composer', () => switchTo('classic'), 1],
  ['goes out without a word', () => click('Submit answer'), 0],
])('an answer that waits for its files %s', async (_, replace, notices) => {
  await show()
  await switchTo('rich')
  await arrives(ask())
  const entry = JSON.stringify({
    v: 1,
    token: 't',
    attachments: [{ name: 'plan.txt', type: 'text/plain', offset: 4 }],
  })
  const getData = (kind: string) =>
    kind === 'text/plain' ? 'see it here' : kind.includes('html') ? '' : entry
  await act(async () => {
    const paste = new Event('paste', { bubbles: true, cancelable: true })
    Object.assign(paste, { clipboardData: { files: [], getData } })
    field().dispatchEvent(paste)
  })
  await enter()
  const notice = document.querySelector('.composer-card [role="alert"]')
  expect(notice?.textContent).toContain('as soon as the pasted files are here')
  await replace()
  await settled()
  const unsent = appended.mock.calls
    .map(([, { content }]) => content)
    .filter((content) => /not (been )?sent/.test(content))
  expect(unsent).toEqual(
    Array(notices).fill(expect.stringContaining('answer has not been sent')),
  )
})
