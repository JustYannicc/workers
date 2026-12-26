// @vitest-environment jsdom
import type { Editor } from '@tiptap/core'
import {
  $getRoot,
  $getSelection,
  $isRangeSelection,
  type LexicalEditor,
} from 'lexical'
import { act, type ComponentProps } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { createDraftAttachmentStore } from '@/lib/attachments/draft-attachments'
import { promptPieces } from '@/lib/attachments/placement'
import type { Attachment } from '@/types/chat'
import { Composer } from '../Composer'
import { RichComposerFromProps } from './tiptap/like-classic/props.fixture'

/** A chip stands in the saved draft where it stands in the editor. */

const stored = vi.hoisted(() => vi.fn())
vi.mock('@/lib/iii-client', async (original) => ({
  ...(await original<object>()),
  getIiiClient: async () => ({}),
}))
vi.mock('@/lib/attachments/prompt-clipboard', async (original) => ({
  ...(await original<object>()),
  promptClipboardEntries: stored,
}))

let root: Root
let store = createDraftAttachmentStore()
let text = ''

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('matchMedia', (media: string) => ({
    matches: false,
    media,
    addEventListener() {},
    removeEventListener() {},
  }))
  vi.stubGlobal('ClipboardEvent', class extends Event {})
  const rect = new DOMRect()
  for (const proto of [Range.prototype, Element.prototype]) {
    Object.assign(proto, {
      getClientRects: () => [rect],
      getBoundingClientRect: () => rect,
    })
  }
  Object.assign(document, { elementFromPoint: () => null })
  store = createDraftAttachmentStore()
  root = createRoot(document.body.appendChild(document.createElement('div')))
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

const file = (id: string, offset?: number): Attachment => ({
  id,
  name: `${id}.txt`,
  type: 'text/plain',
  size: 1,
  ...(offset === undefined ? {} : { offset }),
})
type Props = ComponentProps<typeof Composer>
const render = (
  Shown: typeof Composer | typeof RichComposerFromProps,
  initialText: string,
  files: Attachment[],
  more: Partial<Props> = {},
) => {
  text = initialText
  store.set('c', files)
  return act(async () =>
    root.render(
      <TooltipProvider>
        <Shown
          model="m::x"
          modelOptions={[]}
          permissionMode="manual"
          thinkingLevel="default"
          onModelChange={vi.fn()}
          onThinkingLevelChange={vi.fn()}
          onPermissionModeChange={vi.fn()}
          onSubmit={vi.fn()}
          initialText={initialText || undefined}
          initialAttachments={files}
          onTextChange={(next, places) => {
            store.place('c', text, next, places)
            text = next
          }}
          onAttachmentsChange={(next) => void store.set('c', next)}
          {...more}
        />
      </TooltipProvider>,
    ),
  )
}
/** The saved draft with a `[chip]` at each place. */
const saved = () => {
  const files = store.get('c') ?? []
  return promptPieces(
    text,
    files.map((a) => a.offset),
  )
    .map((p) => (p.kind === 'text' ? p.text : `[${files[p.index].name}]`))
    .join('')
}
const field = () =>
  document.querySelector<HTMLElement>('[contenteditable="true"]') as HTMLElement
const rich = () => (field() as unknown as { editor: Editor }).editor
const classic = () =>
  (field() as unknown as { __lexicalEditor: LexicalEditor }).__lexicalEditor
const later = () =>
  act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 20))
  })

/** A copied prompt with two files, pasted at the caret. */
const pastePrompt = async (
  Shown: typeof Composer | typeof RichComposerFromProps,
) => {
  if (Shown === Composer) {
    await act(async () => classic().update(() => void $getRoot().selectEnd()))
  }
  await act(async () => {
    const entry = JSON.stringify({
      v: 1,
      token: 't',
      attachments: [7, 20].map((offset) => ({
        name: 'x.txt',
        type: 'text/plain',
        offset,
      })),
    })
    const event = new ClipboardEvent('paste', {
      bubbles: true,
      cancelable: true,
    })
    const getData = (kind: string) =>
      kind === 'text/plain'
        ? 'why is  slower than  now'
        : kind.includes('html') || kind.includes('lexical')
          ? ''
          : entry
    Object.assign(event, { clipboardData: { files: [], types: [], getData } })
    field().dispatchEvent(event)
  })
}

describe.each([
  ['classic', Composer],
  ['rich', RichComposerFromProps],
])('the %s composer', (_, Shown) => {
  it('saves the places of a pasted prompt once its files are here', async () => {
    stored.mockImplementation(async () => {
      await new Promise((resolve) => setTimeout(resolve, 5))
      return [file('one'), file('two')]
    })
    await render(Shown, 'hello ', [])
    await pastePrompt(Shown)
    await later()
    expect(saved()).toBe('hello why is [one.txt] slower than [two.txt] now')
  })

  it.each([
    ['the message', {}],
    [
      'a queued message',
      {
        queuedForEdit: [{ id: 'q', text: 'queued ', attachments: [file('a')] }],
        onEditQueued: vi.fn(),
        onReserveQueued: async () => true,
        onReleaseQueued: vi.fn(),
      },
    ],
  ])(
    'replaced with %s, hands its late files over and no more',
    async (what, queue) => {
      let arrive = (_: Attachment[]) => {}
      stored.mockReturnValue(new Promise((resolve) => (arrive = resolve)))
      const props = {
        ...queue,
        onAbandonQueued: vi.fn(),
        onTextChange: vi.fn(),
        onAttachmentsChange: vi.fn(),
      }
      const edited = what === 'a queued message'
      // It opens in an empty box only.
      await render(Shown, edited ? '' : 'hello ', [], props)
      if (edited) {
        const editQueuedRequest = { id: 'q', nonce: 1 }
        await render(Shown, '', [], { ...props, editQueuedRequest })
        await later()
      }
      await pastePrompt(Shown)
      await act(async () => root.render(null))
      expect(props.onAbandonQueued).toHaveBeenCalledTimes(edited ? 1 : 0)
      props.onTextChange.mockClear()
      props.onAttachmentsChange.mockClear()
      await act(async () => arrive([file('one'), file('two')]))
      // The words may have been changed in the next box by now.
      expect(props.onTextChange).not.toHaveBeenCalled()
      expect(props.onAttachmentsChange).toHaveBeenCalledExactlyOnceWith(
        [
          expect.objectContaining({ name: 'one.txt' }),
          expect.objectContaining({ name: 'two.txt' }),
        ],
        { reason: 'attach' },
      )
    },
  )
})

describe('the rich composer', () => {
  const chipAt = () => {
    let at = -1
    rich().state.doc.descendants((node, pos) => {
      if (node.type.name === 'composer-attachment') at = pos
    })
    return at
  }

  it('saves the place of a chip an undo brings back', async () => {
    await render(RichComposerFromProps, 'why is  slow', [file('a', 7)])
    const at = chipAt()
    await act(async () =>
      rich().view.dispatch(rich().state.tr.delete(at, at + 1)),
    )
    expect(saved()).toBe('why is  slow')
    await act(async () => rich().commands.undo())
    expect(saved()).toBe('why is [a.txt] slow')
  })

  it('saves the place of a chip that moves in the same text', async () => {
    await render(RichComposerFromProps, 'why is this', [file('a', 0)])
    await act(async () => {
      const { tr } = rich().state
      const chip = tr.doc.nodeAt(1)
      if (chip) rich().view.dispatch(tr.delete(1, 2).insert(8, chip))
    })
    expect(saved()).toBe('why is [a.txt]this')
  })

  it.each([
    ['- one\ntwo here', 9],
    ['text\n- a\nafter it', 14],
  ])('measures in the text it saves: %j', async (draft, offset) => {
    await render(RichComposerFromProps, draft, [file('a', offset)])
    const before = saved()
    const end = () => rich().state.doc.content.size - 1
    await act(async () =>
      rich().view.dispatch(rich().state.tr.insertText('x', end())),
    )
    await act(async () =>
      rich().view.dispatch(rich().state.tr.delete(end() - 1, end())),
    )
    expect(text).toBe(draft)
    expect(saved()).toBe(before)
  })
})

describe('a queued message in the classic composer', () => {
  const edit = async (content: string, offset: number) => {
    const onAbandonQueued = vi.fn()
    const props: Partial<Props> = {
      queuedForEdit: [
        { id: 'q', text: content, attachments: [file('a', offset)] },
      ],
      onReserveQueued: async () => true,
      onReleaseQueued: vi.fn(),
      onAbandonQueued,
    }
    await render(Composer, '', [], props)
    await render(Composer, '', [], {
      ...props,
      editQueuedRequest: { id: 'q', nonce: 1 },
    })
    await later()
    return onAbandonQueued
  }

  it('opens with the caret at its end', async () => {
    await edit('```\ncode\n```\nwhat is this', 0)
    await act(async () =>
      classic().update(() => {
        const selection = $getSelection()
        if ($isRangeSelection(selection)) selection.insertText('!')
      }),
    )
    expect(field().textContent).toMatch(/what is this!$/)
  })

  it('goes back with its chip where it stands now', async () => {
    const onAbandonQueued = await edit('why is  slow', 7)
    await act(async () =>
      classic().update(() => $getRoot().selectStart().insertText('tell me ')),
    )
    await act(async () => root.render(<div />))
    expect(onAbandonQueued).toHaveBeenCalledWith('q', {
      text: 'tell me why is  slow',
      attachments: [expect.objectContaining({ offset: 15 })],
    })
  })
})
