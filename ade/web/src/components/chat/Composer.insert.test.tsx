// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import {
  attachToChat,
  attachToComposer,
  claimHeldFiles,
  insertIntoComposer,
} from '@/lib/composer-insert'
import type { Attachment } from '@/types/chat'
import { Composer } from './Composer'

/** Text another page puts into a draft that holds only a file. */

const plan: Attachment = {
  id: 'a1',
  name: 'plan.txt',
  type: 'text/plain',
  size: 1,
}

let root: Root
const onSubmit = vi.fn()
const onAttachmentsChange = vi.fn()
const onTextChange = vi.fn()

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  for (const spy of [onSubmit, onAttachmentsChange, onTextChange]) {
    spy.mockReset()
  }
  root = createRoot(document.body.appendChild(document.createElement('div')))
})

afterEach(async () => {
  await act(async () => root.unmount())
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

const render = (props: Partial<React.ComponentProps<typeof Composer>> = {}) =>
  act(async () =>
    root.render(
      <Composer
        model="openai::gpt-6-astra"
        modelOptions={[]}
        permissionMode="manual"
        thinkingLevel="default"
        onModelChange={vi.fn()}
        onThinkingLevelChange={vi.fn()}
        onPermissionModeChange={vi.fn()}
        onSubmit={onSubmit}
        onTextChange={onTextChange}
        onAttachmentsChange={onAttachmentsChange}
        {...props}
      />,
    ),
  )
const editor = () =>
  document.querySelector<HTMLElement>('[contenteditable="true"]')?.textContent
const later = () => new Promise((resolve) => setTimeout(resolve, 20))
const insert = (text: string, options?: { submit?: boolean }) =>
  act(async () => {
    insertIntoComposer(text, options)
    await later()
  })
const answer = (text: string) => ({ text, attachments: [] })

it('keeps the file when a page inserts text', async () => {
  await render({ initialAttachments: [plan] })
  await insert('look at `ade::status`')
  expect(editor()).toContain('plan.txt')
  expect(editor()).toContain('look at `ade::status`')
  expect(onAttachmentsChange).not.toHaveBeenCalled()
  expect(onSubmit).not.toHaveBeenCalled()
})

it('puts a saved file back in its place, and says where it stands now', async () => {
  await render({
    initialText: 'read this first',
    initialAttachments: [{ ...plan, offset: 5 }],
  })
  expect(editor()).toMatch(/read.*plan\.txt.*this first/)
  // jsdom can't measure the text the editor scrolls to.
  Range.prototype.getBoundingClientRect ??= () => new DOMRect()
  await insert('and that')
  const [now, places] = onTextChange.mock.lastCall ?? []
  expect(now).toContain('and that')
  expect(now.slice(0, places.get('a1')).trim()).toBe('read')
  expect(now.slice(places.get('a1')).trim()).toMatch(/^this first/)
})

it('knows of text inserted before anybody was in the editor', async () => {
  await render()
  await insert('look at this')
  expect(onTextChange).toHaveBeenLastCalledWith('look at this', undefined)
})

it('sends an answer once, on its own, and leaves the file in the draft', async () => {
  await render({ initialAttachments: [plan] })
  await insert('Tree: Pear', { submit: true })
  expect(onSubmit).toHaveBeenCalledExactlyOnceWith(answer('Tree: Pear'))
  expect(editor()).toContain('plan.txt')
  expect(editor()).not.toContain('Tree: Pear')
  expect(onAttachmentsChange).not.toHaveBeenCalled()
})

it.each(['', '- ', 'half a thought'])(
  'sends an answer once and leaves the draft %j as it is',
  async (initialText) => {
    await render({ initialText })
    const before = editor()
    await insert('Tree: Pear', { submit: true })
    expect(onSubmit).toHaveBeenCalledExactlyOnceWith(answer('Tree: Pear'))
    expect(editor()).toBe(before)
  },
)

it('sends two answers in a row, and not what a page put in between', async () => {
  await render()
  await act(async () => {
    insertIntoComposer('one', { submit: true })
    insertIntoComposer('look at this')
    insertIntoComposer('two', { submit: true })
    await later()
  })
  expect(onSubmit.mock.calls).toEqual([[answer('one')], [answer('two')]])
  expect(editor()).toBe('look at this')
})

it('answers wait for a chat that cannot send yet, in order', async () => {
  await render({ submitBlocked: true })
  await insert('one', { submit: true })
  await insert('two', { submit: true })
  expect(editor()).toBe('one')
  expect(onSubmit).not.toHaveBeenCalled()
  await render()
  expect(onSubmit.mock.calls).toEqual([[answer('one')], [answer('two')]])
  await render({ submitBlocked: true })
  await render()
  expect(onSubmit).toHaveBeenCalledTimes(2)
})

it('a waiting answer goes out as it was given', async () => {
  await render({ submitBlocked: true })
  await insert('* a\n1. b\n1. c', { submit: true })
  await render()
  expect(onSubmit).toHaveBeenCalledExactlyOnceWith(answer('* a\n1. b\n1. c'))
})

it('attaches a long pasted text, and keeps it with Shift', async () => {
  // jsdom has no clipboard events.
  vi.stubGlobal('ClipboardEvent', class extends Event {})
  const long = 'word '.repeat(7_000)
  const paste = () =>
    act(async () => {
      const field = document.querySelector('[contenteditable="true"]')
      const event = new ClipboardEvent('paste', {
        bubbles: true,
        cancelable: true,
      })
      const getData = (kind: string) => (kind === 'text/plain' ? long : '')
      Object.assign(event, {
        clipboardData: { files: [], items: [], types: ['text/plain'], getData },
      })
      field?.dispatchEvent(event)
      await later()
    })
  await render()
  await insert('look at')
  await paste()
  await paste()
  expect(editor()).toContain('pasted-text.txt')
  expect(editor()).not.toContain('word word')
  expect(document.body.textContent).toContain('attached as a file')
  expect(onAttachmentsChange.mock.lastCall?.[0]).toMatchObject([
    { name: 'pasted-text.txt' },
    { name: 'pasted-text-2.txt' },
  ])
  window.dispatchEvent(
    new KeyboardEvent('keydown', {
      key: 'v',
      code: 'KeyV',
      ctrlKey: true,
      shiftKey: true,
    }),
  )
  await paste()
  expect(editor()).toContain('word word')
})

it('takes the files that waited for its chat', async () => {
  const waiting = () => attachToChat('chat-1', [new File(['x'], 'waiting.txt')])
  expect(waiting()).toBe(false)
  await render({ sessionId: 'chat-1', externalInput: true })
  await act(later)
  expect(editor()).toContain('waiting.txt')
  expect(claimHeldFiles('chat-1')).toHaveLength(0)
})

it('leaves files for its chat to a composer somebody sees', async () => {
  const tab = document.body.firstElementChild as HTMLElement
  const drop = (name: string) => attachToChat('chat-1', [new File(['x'], name)])
  tab.setAttribute('inert', '')
  await render({ sessionId: 'chat-1', externalInput: true })
  expect(drop('behind.txt')).toBe(false)
  await act(later)
  expect(onAttachmentsChange).not.toHaveBeenCalled()
  expect(claimHeldFiles('chat-1')).toHaveLength(1)
  tab.removeAttribute('inert')
  await act(async () => {
    expect(drop('seen.txt')).toBe(true)
    await later()
  })
  expect(editor()).toContain('seen.txt')
  expect(editor()).not.toContain('behind.txt')
})

it('tells two files of one name apart, and takes the name they are kept under', async () => {
  await render()
  const shot = () => new File(['x'], 'image.png', { type: 'image/png' })
  await act(async () => {
    attachToComposer([shot()])
    await later()
  })
  await act(async () => {
    attachToComposer([shot()])
    await later()
  })
  const [chips] = onAttachmentsChange.mock.lastCall as [Attachment[]]
  expect(chips.map(({ name }) => name)).toEqual(['image.png', 'image-2.png'])
  expect(editor()).toMatch(/image\.png.*image-2\.png/)
  // The chat already had an `image-2.png`.
  const synced = { ...chips[1], attachmentId: 'a_2', name: 'image-3.png' }
  await render({ syncedAttachments: [chips[0], synced] })
  expect(editor()).toMatch(/image\.png.*image-3\.png/)
})
