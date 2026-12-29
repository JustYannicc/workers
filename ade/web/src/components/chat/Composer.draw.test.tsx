// @vitest-environment jsdom
import type { Drawing, DrawOnPictureProps } from '@iii-workers/draw'
import type { Editor } from '@tiptap/core'
import {
  $getRoot,
  type LexicalEditor,
  REDO_COMMAND,
  UNDO_COMMAND,
} from 'lexical'
import { act, type ComponentProps } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { typeToCompose } from '@/lib/type-to-compose'
import type { Attachment } from '@/types/chat'
import { Composer } from './Composer'
import { RichComposerFromProps } from './composer/tiptap/like-classic/props.fixture'

/** Drawing on a picture of the draft, in both boxes, up to what is sent. */

const draw = vi.hoisted(() => ({
  paint: vi.fn(),
  shown: null as DrawOnPictureProps | null,
}))
vi.mock('@iii-workers/draw/styles.css', () => ({}))
const pasted = vi.hoisted(() => vi.fn())
vi.mock('@/lib/attachments/prompt-clipboard', async (original) => ({
  ...(await original<object>()),
  promptClipboardEntries: pasted,
}))
const stashed = vi.hoisted(() => vi.fn(async () => {}))
vi.mock('@/lib/prompt-stash', async (original) => ({
  ...(await original<object>()),
  stashPrompt: stashed,
}))
vi.mock('@iii-workers/draw', () => ({
  paint: draw.paint,
  DrawOnPicture: (props: DrawOnPictureProps) => {
    draw.shown = props
    return <button type="button">Box</button>
  },
}))

const marks = { version: 1, width: 1, height: 1, marks: [] } as Drawing
const picture = (id: string, name: string): Attachment => ({
  id,
  name,
  size: 1,
  type: 'image/png',
  file: new File([name], name, { type: 'image/png' }),
  attachmentId: `a_${id}`,
})
/** New ones for every test: marks are kept by the file they are on. */
let shot: Attachment
let other: Attachment

type ComposerProps = ComponentProps<typeof Composer>

let root: Root
let touch = false
let Box: typeof Composer | typeof RichComposerFromProps = Composer
const onAttachmentsChange = vi.fn()
const onSubmit = vi.fn()

beforeEach(async () => {
  shot = picture('shot', 'image.png')
  other = picture('other', 'other.png')
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  touch = false
  vi.stubGlobal('matchMedia', (media: string) => ({
    matches: touch && media.includes('coarse'),
    media,
    addEventListener() {},
    removeEventListener() {},
  }))
  const rect = new DOMRect()
  for (const proto of [Range.prototype, Element.prototype]) {
    Object.assign(proto, {
      getClientRects: () => [rect],
      getBoundingClientRect: () => rect,
    })
  }
  Object.assign(document, { elementFromPoint: () => null })
  for (const spy of [onAttachmentsChange, onSubmit, stashed]) spy.mockClear()
  draw.shown = null
  draw.paint
    .mockReset()
    .mockResolvedValue(new Blob(['painted'], { type: 'image/png' }))
})

const mount = async (held?: Partial<ComposerProps>) => {
  root = createRoot(document.body.appendChild(document.createElement('div')))
  await render(held)
}
const render = (held?: Partial<ComposerProps>) =>
  act(async () => {
    root.render(
      <TooltipProvider>
        <Box
          model="openai::gpt-6-astra"
          modelOptions={[]}
          permissionMode="manual"
          thinkingLevel="default"
          onModelChange={vi.fn()}
          onThinkingLevelChange={vi.fn()}
          onPermissionModeChange={vi.fn()}
          onSubmit={onSubmit}
          onAttachmentsChange={onAttachmentsChange}
          initialAttachments={[shot, other]}
          {...held}
        />
      </TooltipProvider>,
    )
    await later()
  })

afterEach(async () => {
  await act(async () => root.unmount())
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

const later = () => new Promise((resolve) => setTimeout(resolve, 30))
const open = async (name = 'image.png') => {
  document.querySelector<HTMLElement>(`[aria-label="draw on ${name}"]`)?.click()
  // The dialog is a part of its own, loaded with the first click.
  await vi.waitFor(async () => {
    await act(later)
    expect(draw.shown).not.toBeNull()
  }, 4_000)
  return draw.shown as DrawOnPictureProps
}
/** Until the dialog is gone: painting takes its time on a slow machine. */
const gone = () =>
  vi.waitFor(async () => {
    await act(later)
    expect(document.querySelector('[role="dialog"]')).toBeNull()
  }, 4_000)
const press = (props: DrawOnPictureProps) =>
  act(async () => {
    props.onClose()
    await later()
  })
const close = async (props: DrawOnPictureProps) => {
  await press(props)
  await gone()
}
const list = () => onAttachmentsChange.mock.lastCall?.[0] as Attachment[]
const names = () =>
  [...document.querySelectorAll('[data-attachment-node]')].map(
    (chip) => chip.textContent,
  )

const editorOf = () =>
  document.querySelector('[contenteditable=true]') as unknown
const classicEditor = () =>
  (editorOf() as { __lexicalEditor: LexicalEditor }).__lexicalEditor
const richEditor = () => (editorOf() as { editor: Editor }).editor
const step = (what: 'undo' | 'redo') =>
  act(async () => {
    if (Box === Composer) {
      const command = what === 'undo' ? UNDO_COMMAND : REDO_COMMAND
      classicEditor().dispatchCommand(command, undefined)
    } else richEditor().commands[what]()
    await later()
  })
const key = (target: Element, name: string, more: KeyboardEventInit = {}) =>
  act(async () => {
    target.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: name,
        bubbles: true,
        cancelable: true,
        ...more,
      }),
    )
    await later()
  })

describe.each([
  ['classic', Composer],
  ['rich', RichComposerFromProps],
])('in the %s box', (_, Shown) => {
  beforeEach(async () => {
    Box = Shown
    await mount()
  })

  it('puts the painted picture in the place of the one drawn on', async () => {
    const props = await open()
    expect(props).toMatchObject({ picture: shot.file, notes: false })
    props.onChange(marks)
    await close(props)
    expect(document.querySelector('[role="dialog"]')).toBeNull()
    expect(onAttachmentsChange).toHaveBeenLastCalledWith(expect.anything(), {
      reason: 'replace',
    })
    const [painted, kept] = list()
    expect(kept.file).toBe(other.file)
    expect(kept.attachmentId).toBe('a_other')
    expect(painted.id).not.toBe('shot')
    // It is stored as a new file: the old copy has no marks.
    expect(painted.attachmentId).toBeUndefined()
    expect(await painted.file?.text()).toBe('painted')
    expect(names()).toHaveLength(2)
    expect(
      document.querySelectorAll(`[data-attachment-node="${painted.id}"]`),
    ).toHaveLength(1)

    // Opened again it is the original with its marks, and without them again
    // the original.
    draw.shown = null
    const again = await open()
    expect(again).toMatchObject({ picture: shot.file, drawing: marks })
    again.onChange(null)
    await close(again)
    expect(list()[0].file).toBe(shot.file)
  })

  it('changes nothing when nothing was drawn', async () => {
    await close(await open())
    expect(document.querySelector('[role="dialog"]')).toBeNull()
    expect(onAttachmentsChange).not.toHaveBeenCalled()
  })

  it('keeps the picture and says so when it can’t be painted', async () => {
    draw.paint.mockRejectedValue(new Error('too large'))
    const props = await open()
    props.onChange(marks)
    await close(props)
    expect(onAttachmentsChange).not.toHaveBeenCalled()
    expect(document.body.textContent).toContain('could not be put on image.png')
    // The marks are there when the picture is opened again, and only then.
    await act(async () => root.unmount())
    draw.shown = null
    await mount()
    expect(draw.shown).toBeNull()
    expect(await open()).toMatchObject({ picture: shot.file, drawing: marks })
  })

  // Prevents: the only stored copy deleted before the other one is back.
  it('tells an undo as one change', async () => {
    const props = await open()
    props.onChange(marks)
    await close(props)
    const painted = list()[0]
    onAttachmentsChange.mockClear()
    await step('undo')
    expect(onAttachmentsChange).toHaveBeenCalledExactlyOnceWith(
      expect.anything(),
      { reason: 'replace' },
    )
    expect(list().map((a) => a.id)).toEqual(['other', 'shot'])
    expect(list()[1].attachmentId).toBeUndefined()

    onAttachmentsChange.mockClear()
    await step('redo')
    expect(onAttachmentsChange).toHaveBeenCalledExactlyOnceWith(
      expect.anything(),
      { reason: 'replace' },
    )
    expect(list().map((a) => a.id)).toEqual(['other', painted.id])
  })

  // Prevents: a message that goes out with the picture without its marks.
  it('stays open until the marks are on the picture', async () => {
    let painted = (_: Blob) => {}
    draw.paint.mockReturnValue(
      new Promise<Blob>((resolve) => {
        painted = resolve
      }),
    )
    const props = await open()
    props.onChange(marks)
    await press(props)
    expect(document.querySelector('[role="dialog"]')).not.toBeNull()
    await act(async () => {
      painted(new Blob(['late'], { type: 'image/png' }))
      await later()
    })
    await gone()
    expect(document.querySelector('[role="dialog"]')).toBeNull()
    expect(await list()[0].file?.text()).toBe('late')
  })

  // Prevents: marks lost because another chat was opened by keyboard.
  it('opens again with its marks when the composer went away meanwhile', async () => {
    const props = await open()
    props.onChange(marks)
    await act(async () => root.unmount())
    draw.shown = null
    await mount()
    expect(draw.shown).toMatchObject({ picture: shot.file, drawing: marks })
    await close(draw.shown as unknown as DrawOnPictureProps)
    expect(await list()[0].file?.text()).toBe('painted')
  })

  // Prevents: a painting that ends late writing the old composer's list.
  it('changes nothing in a composer that is gone when the painting ends', async () => {
    let painted = (_: Blob) => {}
    draw.paint.mockReturnValue(
      new Promise<Blob>((resolve) => {
        painted = resolve
      }),
    )
    const props = await open()
    props.onChange(marks)
    await press(props)
    await act(async () => root.unmount())
    await act(async () => {
      painted(new Blob(['late'], { type: 'image/png' }))
      await later()
    })
    expect(onAttachmentsChange).not.toHaveBeenCalled()
  })

  // Prevents: a send that waited for the chat going out under the dialog.
  it('sends nothing while somebody draws', async () => {
    const claimDraftSend = vi.fn(() => 'look')
    const chat = { initialText: 'look', holdSubmit: true, claimDraftSend }
    await act(async () => root.unmount())
    await mount({ ...chat, submitBlocked: true })
    const props = await open()
    props.onChange(marks)
    await render({ ...chat, submitBlocked: false })
    expect(onSubmit).not.toHaveBeenCalled()
    await close(props)
    expect(onSubmit).toHaveBeenCalledOnce()
    const [{ attachments }] = onSubmit.mock.lastCall as [
      { attachments: Attachment[] },
    ]
    expect(await attachments[0].file?.text()).toBe('painted')
    expect(attachments.map((a) => typeof a.offset)).toEqual([
      'number',
      'number',
    ])
  })

  // Prevents: the picture without its marks sent by a send decided earlier.
  it('drops a decided send when the marks can’t be painted', async () => {
    draw.paint.mockRejectedValue(new Error('too large'))
    let decided: string | undefined = 'look'
    const claimDraftSend = () => {
      const text = decided
      decided = undefined
      return text
    }
    const chat = { initialText: 'look', claimDraftSend }
    await act(async () => root.unmount())
    await mount({ ...chat, submitBlocked: true })
    const props = await open()
    props.onChange(marks)
    await render({ ...chat, submitBlocked: false })
    await close(props)
    expect(onSubmit).not.toHaveBeenCalled()
  })

  // Prevents: a phone's keyboard over the chat, and on a computer the next
  // letters written nowhere.
  it('has the caret after closing, unless it is a phone', async () => {
    for (const phone of [false, true]) {
      touch = phone
      await act(async () => root.unmount())
      shot = picture('shot', 'image.png')
      await mount()
      // Whether it then has it, only a browser tells: jsdom leaves it out here.
      const asked =
        Box === Composer ? vi.spyOn(classicEditor(), 'focus') : undefined
      draw.shown = null
      const props = await open()
      ;(document.activeElement as HTMLElement | null)?.blur()
      props.onChange(marks)
      await close(props)
      const has = () =>
        asked
          ? asked.mock.calls.length > 0
          : document.activeElement === editorOf()
      // It comes with a later frame, which takes its time on a slow machine.
      if (!phone) await vi.waitFor(() => expect(has()).toBe(true), 4_000)
      await act(later)
      expect(has()).toBe(!phone)
    }
  })

  // Prevents: a WebP that comes out under the name of a file beside it.
  it('gives the painted picture a name of its own', async () => {
    await act(async () => root.unmount())
    const webp = { ...picture('webp', 'other.webp'), type: 'image/webp' }
    await mount({ initialAttachments: [webp, other] })
    const props = await open('other.webp')
    props.onChange(marks)
    await close(props)
    const [painted, kept] = list()
    expect(kept.name).toBe('other.png')
    expect(painted.name).toBe('other-2.png')
  })

  // Prevents: a send for the picture as it was, going out after the drawing.
  it('takes back a send that waited when the drawing opens', async () => {
    const chat = { initialText: 'look', holdSubmit: true }
    const sendsWhile = async (between: () => Promise<void>) => {
      await act(async () => root.unmount())
      onSubmit.mockClear()
      await mount({ ...chat, submitBlocked: true })
      await act(async () => {
        document
          .querySelector<HTMLElement>('[aria-label="send message"]')
          ?.click()
      })
      await between()
      await render({ ...chat, submitBlocked: false })
      return onSubmit.mock.calls.length
    }
    expect(await sendsWhile(async () => {})).toBe(1)
    // Nothing is drawn, so nothing else takes the send back.
    expect(await sendsWhile(async () => close(await open()))).toBe(0)
  })

  // Prevents: letters for the tools written into the message behind them.
  it('writes nothing into the box behind the dialog', async () => {
    const off = typeToCompose()
    await open()
    const tool = document.querySelector('[role="dialog"] button') as HTMLElement
    tool.focus()
    await key(tool, 'r')
    const paste = Object.assign(
      new Event('paste', { bubbles: true, cancelable: true }),
      {
        clipboardData: {
          files: [],
          types: ['text/plain'],
          getData: () => 'words',
        },
      },
    )
    await act(async () => void tool.dispatchEvent(paste))
    off()
    expect((editorOf() as Element).textContent).not.toMatch(/r$|words/)
    expect(onAttachmentsChange).not.toHaveBeenCalled()
  })

  it('draws on the picture of a queued message, which its edit then has', async () => {
    const onEditQueued = vi.fn()
    await act(async () => root.unmount())
    await mount({
      initialAttachments: [],
      onEditQueued,
      queuedForEdit: [{ id: 'q', text: 'queued', attachments: [shot] }],
    })
    await act(async () => (editorOf() as HTMLElement).focus())
    if (Box === Composer) {
      await act(async () => {
        classicEditor().update(() => void $getRoot().selectStart())
        await later()
      })
    }
    await key(editorOf() as Element, 'ArrowUp')
    const props = await open()
    props.onChange(marks)
    await close(props)
    expect(onAttachmentsChange).not.toHaveBeenCalled()
    await act(async () => {
      document
        .querySelector<HTMLElement>('[aria-label="send message"]')
        ?.click()
      await later()
    })
    const [id, edit] = onEditQueued.mock.lastCall as [
      string,
      { text: string; attachments: Attachment[] },
    ]
    expect([id, edit.text]).toEqual(['q', 'queued'])
    expect(await edit.attachments[0].file?.text()).toBe('painted')
  })
})

describe('in the rich box alone', () => {
  beforeEach(() => {
    Box = RichComposerFromProps
  })
  const places = () =>
    [...document.querySelectorAll('[data-attachment-node]')].map((chip) =>
      chip.getAttribute('data-attachment-node'),
    )

  // Prevents: the picture without marks staying where it stands a second time.
  it('paints a chip that stands twice at both places, as one step', async () => {
    await mount({ initialAttachments: [shot] })
    await act(async () => {
      richEditor().commands.insertContent([
        { type: 'text', text: ' and ' },
        { type: 'composer-attachment', attrs: { id: 'shot' } },
      ])
      await later()
    })
    expect(places()).toEqual(['shot', 'shot'])
    onAttachmentsChange.mockClear()
    const props = await open()
    props.onChange(marks)
    await close(props)
    const [painted, ...more] = list()
    expect(more).toEqual([])
    expect(places()).toEqual([painted.id, painted.id])
    expect(onAttachmentsChange).toHaveBeenCalledOnce()

    onAttachmentsChange.mockClear()
    await step('undo')
    expect(places()).toEqual(['shot', 'shot'])
    expect(onAttachmentsChange).toHaveBeenCalledExactlyOnceWith(
      [expect.objectContaining({ id: 'shot' })],
      { reason: 'replace' },
    )
  })

  // Prevents: a send that waited for a file going out under the dialog.
  it('takes back a send that waits for a file', async () => {
    let arrive = (_: Attachment[]) => {}
    pasted.mockReturnValue(
      new Promise((resolve) => {
        arrive = resolve
      }),
    )
    await mount({ initialText: 'look', initialAttachments: [shot] })
    const entry = JSON.stringify({
      v: 1,
      token: 't',
      attachments: [{ name: 'plan.txt', type: 'text/plain' }],
    })
    const getData = (kind: string) =>
      /text\/(plain|html)/.test(kind) ? '' : entry
    await act(async () => {
      ;(editorOf() as Element).dispatchEvent(
        Object.assign(new Event('paste', { bubbles: true, cancelable: true }), {
          clipboardData: { files: [], getData },
        }),
      )
    })
    await act(async () => {
      document
        .querySelector<HTMLElement>('[aria-label="send message"]')
        ?.click()
    })
    expect(document.body.textContent).toContain('as soon as its files are here')
    const props = await open()
    expect(document.body.textContent).not.toContain('its files are here')
    const plan = { ...picture('plan', 'plan.txt'), type: 'text/plain' }
    await act(async () => arrive([plan]))
    props.onChange(marks)
    await close(props)
    expect(onSubmit).not.toHaveBeenCalled()
    expect(list().map((a) => a.name)).toEqual(['image.png', 'plan.txt'])
  })

  // Prevents: the draft put aside, without its marks, by a key for the tools.
  it('puts no draft aside while somebody draws', async () => {
    await mount()
    const stash = { ctrlKey: true, code: 'KeyS' }
    const props = await open()
    // Also with the caret still in the box, as before the dialog has it.
    for (const at of [document.querySelector('[role="dialog"]'), editorOf()])
      await key(at as Element, 's', stash)
    expect(stashed).not.toHaveBeenCalled()
    await close(props)
    await key(editorOf() as Element, 's', stash)
    expect(stashed).toHaveBeenCalledOnce()
  })
})
