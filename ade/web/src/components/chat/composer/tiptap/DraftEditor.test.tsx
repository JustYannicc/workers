// @vitest-environment jsdom
import { act, createRef } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { Attachment } from '@/types/chat'
import { DraftEditor, type DraftEditorHandle } from './DraftEditor'

const file = (id: string): Attachment => ({
  id,
  name: `${id}.txt`,
  type: 'text/plain',
  size: 1,
})

let root: Root
let host: HTMLDivElement
const onChange = vi.fn()
const submit = vi.fn()
const history = vi.fn(() => false)
const ref = createRef<DraftEditorHandle>()

beforeEach(() => {
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
  vi.clearAllMocks()
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
})

async function open(text = '', files: Attachment[] = []) {
  await act(async () =>
    root.render(
      <TooltipProvider>
        <DraftEditor
          ref={ref}
          initialText={text}
          initialChips={files.map((f) => f.id)}
          placeholder="Send a message…"
          ariaLabel="message composer"
          disabled={false}
          autoFocus={false}
          chips={{ attachments: files }}
          keys={{ sendKey: 'enter', submit, menu: () => false, history }}
          onChange={onChange}
          onPaste={() => false}
          onCopy={() => {}}
        />
      </TooltipProvider>,
    ),
  )
  return ref.current!
}
const saved = () => onChange.mock.lastCall?.[0]
const type = (text: string) =>
  act(async () => {
    const view = ref.current!.editor()!.view
    for (const char of text) {
      const { from, to } = view.state.selection
      const insert = () => view.state.tr.insertText(char, from, to)
      const taken = view.someProp('handleTextInput', (f) =>
        f(view, from, to, char, insert),
      )
      if (!taken) view.dispatch(insert())
    }
  })
const press = (key: string, init: KeyboardEventInit = {}) =>
  act(async () => {
    const view = ref.current!.editor()!.view
    const event = new KeyboardEvent('keydown', {
      key,
      cancelable: true,
      ...init,
    })
    view.someProp('handleKeyDown', (f) => f(view, event))
  })

it('opens a draft without reporting a change', async () => {
  const handle = await open('- one\ntwo', [file('a')])
  expect(onChange).not.toHaveBeenCalled()
  expect(handle.read().chips).toEqual([{ id: 'a', offset: 0 }])
  expect(host.querySelector('[data-attachment-node="a"]')).not.toBeNull()
})

it('reports typing as Markdown', async () => {
  await open()
  await type('- one')
  await press('Enter', { shiftKey: true })
  await type('two **bold** `x` ')
  expect(saved()).toBe('- one\n- two **bold** `x` ')
})

it('turns a finished token into its chip and keeps its text', async () => {
  await open()
  await type('see #file(src/a.ts:3-9) and /skill:review ')
  expect(saved()).toBe('see #file(src/a.ts:3-9) and /skill:review ')
  expect(host.querySelector('[data-file-path="src/a.ts:3-9"]')).not.toBeNull()
  expect(
    host.querySelector('[data-slash-command="/skill:review"]'),
  ).not.toBeNull()
})

it('sends on Enter and breaks the line on Shift+Enter', async () => {
  await open('hello')
  await press('Enter')
  expect(submit).toHaveBeenCalledTimes(1)
  await press('Enter', { shiftKey: true })
  await type('there')
  expect(saved()).toBe('hello\nthere')
  expect(submit).toHaveBeenCalledTimes(1)
})

it('nests a list item with Tab and keeps the chips in place', async () => {
  const handle = await open('- one\n- two')
  await act(async () => handle.insertChips(['a'], 'caret'))
  await press('Tab')
  expect(saved()).toBe('- one\n  - two ')
  expect(handle.read().chips).toEqual([
    { id: 'a', offset: '- one\n  - two'.length },
  ])
  await press('Tab', { shiftKey: true })
  expect(saved()).toBe('- one\n- two ')
  expect(onChange.mock.lastCall?.[1]).toEqual(['a'])
})

it('reports a chip that is deleted and one that comes back', async () => {
  const handle = await open('hi ', [file('a')])
  const editor = handle.editor()!
  await act(async () => editor.commands.selectAll())
  await act(async () => editor.commands.deleteSelection())
  expect(onChange.mock.lastCall).toEqual(['', []])
  await act(async () => editor.commands.undo())
  expect(onChange.mock.lastCall?.[1]).toEqual(['a'])
})

it('reads inserted text as a draft, in one undo step', async () => {
  const handle = await open('before')
  await press('Enter', { shiftKey: true })
  await act(async () =>
    handle.insertText('1. one\n2. two\n```ts\nconst a = 1\n```'),
  )
  expect(saved()).toBe('before\n1. one\n2. two\n```ts\nconst a = 1\n```')
  await act(async () => handle.editor()!.commands.undo())
  expect(saved()).toBe('before\n')
})

it('loads another text without a report or an undo into the old one', async () => {
  const handle = await open('mine')
  await act(async () => handle.load('queued', ['a']))
  expect(onChange).not.toHaveBeenCalled()
  expect(handle.editor()!.commands.undo()).toBe(false)
  expect(handle.read().text).toBe(' queued')
})

it('wraps selected words in the mark typed over them', async () => {
  const handle = await open('make this bold')
  await act(async () =>
    handle.editor()!.commands.setTextSelection({ from: 6, to: 10 }),
  )
  await type('`')
  expect(saved()).toBe('make `this` bold')
})
