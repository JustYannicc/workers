// @vitest-environment jsdom
import { act, type ComponentProps } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { fakeIndexedDb } from '@/lib/indexed-db.fixture'
import * as store from '@/lib/prompt-stash'
import type { Attachment } from '@/types/chat'
import { RichComposerFromProps } from '../tiptap/like-classic/props.fixture'

type Props = ComponentProps<typeof RichComposerFromProps>
let root: Root
const onSubmit = vi.fn()
const onTextChange = vi.fn()
const onAttachmentsChange = vi.fn()

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('indexedDB', fakeIndexedDb())
  vi.stubGlobal('matchMedia', (media: string) => ({
    matches: false,
    media,
    addEventListener: () => {},
    removeEventListener: () => {},
  }))
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  const nowhere = new DOMRect()
  for (const prototype of [Range.prototype, Element.prototype]) {
    Object.assign(prototype, {
      getClientRects: () => [nowhere],
      getBoundingClientRect: () => nowhere,
    })
  }
  Object.assign(document, { elementFromPoint: () => null })
  vi.clearAllMocks()
  root = createRoot(document.body.appendChild(document.createElement('div')))
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.innerHTML = ''
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

const settle = () => act(async () => new Promise((r) => setTimeout(r, 5)))
const render = async (props: Partial<Props> = {}) => {
  await act(async () =>
    root.render(
      <TooltipProvider>
        <RichComposerFromProps
          composerId="a"
          model="made-up::model"
          modelOptions={[]}
          permissionMode="manual"
          thinkingLevel="default"
          onModelChange={vi.fn()}
          onThinkingLevelChange={vi.fn()}
          onPermissionModeChange={vi.fn()}
          onSubmit={onSubmit}
          onTextChange={onTextChange}
          onAttachmentsChange={onAttachmentsChange}
          autoFocus
          {...props}
        />
        <input id="other" />
      </TooltipProvider>,
    ),
  )
  await settle()
}
const field = () => document.querySelector<HTMLElement>('.composer-rich')!
const editor = () =>
  (field() as unknown as { editor: import('@tiptap/core').Editor }).editor
const words = () => [...field().children].map((p) => p.textContent).join('\n')
const type = (text: string) =>
  act(async () => {
    editor().view.focus()
    editor().view.dispatch(editor().state.tr.insertText(text))
  })
// jsdom is no Mac: Mod is Ctrl.
const press = async (
  key: string,
  init: KeyboardEventInit = {},
  on: Element = field(),
) => {
  const event = new KeyboardEvent('keydown', {
    key,
    bubbles: true,
    cancelable: true,
    ...init,
  })
  await act(async () => void on.dispatchEvent(event))
  await settle()
  return event
}
const save = (on?: Element) => press('s', { ctrlKey: true }, on)
const badge = () => document.querySelector<HTMLElement>('[data-stash-badge]')
const rows = () =>
  [...document.querySelectorAll('[data-stash-restore]')].map(
    (row) => row.textContent,
  )
const stashed = async (...texts: string[]) => {
  for (const text of texts) {
    await act(async () => store.stashPrompt(text, []))
    await settle()
  }
}

it('puts the draft aside and gets it back with the same keys', async () => {
  await render()
  await type('one two')
  expect((await save()).defaultPrevented).toBe(true)
  expect(words()).toBe('')
  expect(onTextChange).toHaveBeenLastCalledWith('')
  expect(badge()?.textContent).toBe('Stash1')
  await save()
  expect(words()).toBe('one two')
  expect(badge()).toBeNull()
})

it('brings files back in their places, with their bytes', async () => {
  const file: Attachment = {
    id: 'f',
    name: 'plan.txt',
    size: 4,
    type: 'text/plain',
    offset: 4,
    file: new File(['plan'], 'plan.txt', { type: 'text/plain' }),
  }
  await render({ initialText: 'see it', initialAttachments: [file] })
  await save()
  expect(onAttachmentsChange).toHaveBeenLastCalledWith([], {
    reason: 'remove',
  })
  await save()
  const [[back]] = onAttachmentsChange.mock.lastCall as [Attachment[]]
  expect(back).toMatchObject({ name: 'plan.txt' })
  expect(back.id).not.toBe('f')
  expect(back.attachmentId).toBeUndefined()
  expect(await back.file?.text()).toBe('plan')
  await press('Enter')
  expect(onSubmit.mock.lastCall?.[0]).toMatchObject({
    text: 'see it',
    attachments: [{ name: 'plan.txt', offset: 4 }],
  })
})

it('adds a stashed one below what is written', async () => {
  await render()
  await stashed('older', 'newer')
  await save()
  expect(rows()).toEqual(['newer', 'older'])
  await press('ArrowDown')
  await press('Enter')
  expect(words()).toBe('older')
  expect(rows()).toEqual([])
  await act(async () => badge()?.click())
  await press('Enter')
  expect(words()).toMatch(/^older\n+newer$/)
})

it('Escape closes the list; a deleted one can come back', async () => {
  await render()
  await stashed('one', 'two')
  await save()
  await press('Backspace', { ctrlKey: true })
  expect(rows()).toEqual(['one'])
  const undo = [...document.querySelectorAll('button')].find(
    (button) => button.textContent === 'Undo',
  )
  await act(async () => undo?.click())
  await settle()
  expect(rows()).toEqual(['two', 'one'])
  await press('Escape')
  expect(rows()).toEqual([])
  expect(words()).toBe('')
})

it('keeps the draft when it could not be stored, and says why', async () => {
  await render()
  await type('one')
  vi.stubGlobal('indexedDB', undefined)
  await save()
  expect(words()).toBe('one')
  expect(document.querySelector('[role="alert"]')?.textContent).toContain(
    'Not stashed',
  )
})

it('keeps what was written while it was stored', async () => {
  await render()
  await type('one')
  await act(async () => {
    field().dispatchEvent(
      new KeyboardEvent('keydown', { key: 's', ctrlKey: true, bubbles: true }),
    )
    editor().view.dispatch(editor().state.tr.insertText(' two'))
  })
  await settle()
  expect(words()).toBe('one two')
  expect(badge()?.textContent).toBe('Stash1')
})

it('leaves Save to the rest of the page', async () => {
  await render()
  await type('one')
  const other = document.querySelector('#other') as Element
  expect((await save(other)).defaultPrevented).toBe(false)
  expect(words()).toBe('one')
  // The caret is nowhere: the composer used last.
  Object.assign(Element.prototype, { checkVisibility: () => true })
  await save(document.body)
  expect(words()).toBe('')
})

it('does not stash a message of the queue', async () => {
  const queuedForEdit = [{ id: 'q', text: 'waits', attachments: [] }]
  await render({ queuedForEdit, onEditQueued: vi.fn() })
  await press('ArrowUp')
  await save()
  expect(words()).toBe('waits')
  expect(document.querySelector('[role="alert"]')?.textContent).toContain(
    'queue',
  )
})
