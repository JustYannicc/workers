// @vitest-environment jsdom
import { closeHistory } from '@tiptap/pm/history'
import { act, type ComponentProps } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { SkillEntry } from '@/lib/backend/directory-prompts'
import { claudeCodePermissions } from '@/lib/chat-permissions'
import { attachToComposer, insertIntoComposer } from '@/lib/composer-insert'
import {
  getMentionRuntime,
  type MentionRuntime,
  setMentionRuntime,
} from '@/lib/mentions/runtime'
import { expandSlashInvocations } from '@/lib/slash-commands'
import type { Attachment } from '@/types/chat'
import { RichComposerFromProps } from './like-classic/props.fixture'

/** What the classic composer's own tests, run here too, do not cover. */

const skills = vi.hoisted(() => vi.fn())
vi.mock('@/lib/backend/directory-prompts', async (original) => ({
  ...(await original<object>()),
  listSkills: skills,
}))
vi.mock('@/lib/iii-client', async (original) => ({
  ...(await original<object>()),
  getIiiClient: async () => ({ call: async () => ({}) }),
}))
const functions = vi.hoisted(() => ({
  load: vi.fn(async () => {}),
  loading: vi.fn(() => false),
}))
vi.mock('@/hooks/use-functions-catalog', async (original) => ({
  ...(await original<object>()),
  loadFunctionsCatalog: functions.load,
  useFunctionsLoading: functions.loading,
}))
const stored = vi.hoisted(() => vi.fn())
vi.mock('@/lib/attachments/prompt-clipboard', async (original) => ({
  ...(await original<object>()),
  promptClipboardEntries: stored,
}))
const readFiles = vi.hoisted(() => vi.fn())
vi.mock('@/lib/attachments/from-files', async (original) => ({
  ...(await original<object>()),
  attachmentsFromFiles: readFiles,
}))

type Props = ComponentProps<typeof RichComposerFromProps>
let root: Root
let phone = false
const onSubmit = vi.fn()
const onTextChange = vi.fn()
const onAttachmentsChange = vi.fn()
const providers = vi.fn(async () => [])
const ownRuntime = getMentionRuntime()

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('matchMedia', (media: string) => ({
    matches: phone,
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
  phone = false
  vi.clearAllMocks()
  skills.mockResolvedValue([])
  readFiles.mockImplementation(async (files: File[]) => files.map(asRead))
  setMentionRuntime({
    listProviders: providers,
    search: async () => [],
    get: async () => null,
  } as MentionRuntime)
  root = createRoot(document.body.appendChild(document.createElement('div')))
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.innerHTML = ''
  setMentionRuntime(ownRuntime)
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

const render = (props: Partial<Props> = {}) =>
  act(async () =>
    root.render(
      <TooltipProvider>
        <RichComposerFromProps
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
          {...props}
        />
      </TooltipProvider>,
    ),
  )
const field = () => document.querySelector<HTMLElement>('.composer-rich')!
const editor = () =>
  (field() as unknown as { editor: import('@tiptap/core').Editor }).editor
const type = (text: string) =>
  act(async () => {
    editor().view.focus()
    for (const char of text) {
      editor().view.dispatch(editor().state.tr.insertText(char))
    }
  })
const press = (key: string, init: KeyboardEventInit = {}) =>
  act(async () => {
    field().dispatchEvent(
      new KeyboardEvent('keydown', {
        key,
        bubbles: true,
        cancelable: true,
        ...init,
      }),
    )
  })
const button = (label: string) =>
  document.querySelector<HTMLElement>(`[aria-label="${label}"]`)!
const click = (label: string) => act(async () => button(label).click())
const rows = () =>
  [...document.querySelectorAll('[data-composer-menu] [role="option"]')].map(
    (row) => row.textContent,
  )
const active = () =>
  document.querySelector('[data-composer-menu] [aria-selected="true"]')
    ?.textContent

const plan: Attachment = {
  id: 'stored',
  name: 'plan.txt',
  type: 'text/plain',
  size: 1,
}
const paste = (words: string, offset?: number) =>
  act(async () => {
    const entry = JSON.stringify({
      v: 1,
      token: 't',
      attachments: [{ name: 'plan.txt', type: 'text/plain', offset }],
    })
    const event = Object.assign(
      new Event('paste', { bubbles: true, cancelable: true }),
      {
        clipboardData: {
          files: [],
          getData: (kind: string) =>
            kind === 'text/plain' ? words : kind.includes('html') ? '' : entry,
        },
      },
    )
    field().dispatchEvent(event)
  })

it('attaches a long pasted text, and keeps it with Shift', async () => {
  const long = 'word '.repeat(7_000)
  const pasteText = (text: string) =>
    act(async () => {
      const event = Object.assign(
        new Event('paste', { bubbles: true, cancelable: true }),
        {
          clipboardData: {
            files: [],
            getData: (kind: string) => (kind === 'text/plain' ? text : ''),
          },
        },
      )
      field().dispatchEvent(event)
    })
  await render()
  await pasteText(long)
  await pasteText(long)
  expect(field().textContent).not.toContain('word word')
  expect(document.body.textContent).toContain('attached as a file')
  await click('send message')
  const sent = onSubmit.mock.calls[0][0] as { attachments: Attachment[] }
  expect(sent.attachments.map((file) => file.name)).toEqual([
    'pasted-text.txt',
    'pasted-text-2.txt',
  ])
  field().dispatchEvent(
    new KeyboardEvent('keydown', {
      key: 'v',
      code: 'KeyV',
      metaKey: true,
      shiftKey: true,
      bubbles: true,
    }),
  )
  await pasteText(long)
  expect(field().textContent).toContain('word word')
})

const asRead = ({ name, type, size }: File): Attachment => ({
  id: name,
  name,
  type,
  size,
})
const picture = (name: string) => new File(['x'], name, { type: 'image/png' })
/** A file dropped, pasted or handed over by a page. */
const add = (name: string) => act(async () => attachToComposer([picture(name)]))
const chips = () =>
  [...document.querySelectorAll('[data-attachment-node]')].map((chip) =>
    chip.getAttribute('data-attachment-node'),
  )
/** An input method starts a word, or is done with it. */
const compose = (step: 'start' | 'end') =>
  act(async () => {
    field().dispatchEvent(
      new CompositionEvent(`composition${step}`, { bubbles: true }),
    )
  })

it('leaves a press to the pickers, and to a phone its caret', async () => {
  const press = (target: Element) => {
    const event = new Event('mousedown', { bubbles: true, cancelable: true })
    target.dispatchEvent(event)
    return event.defaultPrevented
  }
  await render()
  expect(press(button('send message'))).toBe(false)
  phone = true
  await act(async () => root.unmount())
  root = createRoot(document.body.appendChild(document.createElement('div')))
  await render()
  expect(press(button('send message'))).toBe(true)
  await render({ compact: true })
  expect(press(button('send message'))).toBe(true)
  expect(press(button('attach files, model and settings'))).toBe(true)
})

it('keeps the editor when a side chat changes its layout', async () => {
  phone = true
  await render({ compact: true })
  await type('half a thought')
  const before = field()
  await render({ compact: false })
  expect(field()).toBe(before)
})

it.each([
  ['with words', 'see it here', 4, 'see it here'],
  ['alone', '', undefined, ''],
])(
  'holds a send until the pasted files are here, %s',
  async (_, words, offset, text) => {
    let arrive = (_: Attachment[]) => {}
    stored.mockReturnValue(new Promise((resolve) => (arrive = resolve)))
    await render(words ? {} : { initialText: 'look' })
    await paste(words, offset)
    await click('send message')
    expect(onSubmit).not.toHaveBeenCalled()
    expect(document.querySelector('[role="alert"]')).not.toBeNull()
    await act(async () => arrive([plan]))
    expect(onSubmit).toHaveBeenCalledTimes(1)
    const [sent] = onSubmit.mock.lastCall!
    expect(sent.text).toBe(text || 'look')
    expect(sent.attachments).toHaveLength(1)
    expect(document.querySelector('[role="alert"]')).toBeNull()
    await type('next')
    await click('send message')
    expect(onSubmit).toHaveBeenLastCalledWith({ text: 'next', attachments: [] })
  },
)

it('does not send when a pasted file is too big to attach', async () => {
  let arrive = (_: Attachment[]) => {}
  stored.mockReturnValue(new Promise((resolve) => (arrive = resolve)))
  await render({ initialText: 'look' })
  await paste('')
  await click('send message')
  await act(async () => arrive([{ ...plan, size: 10 ** 12 }]))
  expect(onSubmit).not.toHaveBeenCalled()
  expect(document.querySelector('[role="alert"]')?.textContent).toContain(
    'not attached',
  )
})

it('waits for the files of every paste, not only the first', async () => {
  const arrive: Array<(files: Attachment[]) => void> = []
  stored.mockImplementation(
    () => new Promise((resolve) => arrive.push(resolve)),
  )
  await render()
  await paste('one here ', 4)
  await paste('two here', 4)
  await click('send message')
  await act(async () => arrive[1]([plan]))
  expect(onSubmit).not.toHaveBeenCalled()
  await act(async () => arrive[0]([plan]))
  expect(onSubmit).toHaveBeenCalledTimes(1)
  expect(onSubmit.mock.lastCall![0].attachments).toHaveLength(2)
})

it('does not send what was changed while its files were on their way', async () => {
  let arrive = (_: Attachment[]) => {}
  stored.mockReturnValue(new Promise((resolve) => (arrive = resolve)))
  await render()
  await paste('see it here', 4)
  await click('send message')
  await type(' and more')
  await act(async () => arrive([plan]))
  expect(onSubmit).not.toHaveBeenCalled()
})

it.each([
  ['with a send that waits', true],
  ['with none', false],
])(
  'a box that was replaced only hands its late files over, %s',
  async (_, sends) => {
    let arrive = (_: Attachment[]) => {}
    stored.mockReturnValue(new Promise((resolve) => (arrive = resolve)))
    const onHeldDropped = vi.fn()
    await render({ onHeldDropped })
    await paste('see it here', 4)
    if (sends) await click('send message')
    await act(async () => root.render(null))
    expect(onHeldDropped.mock.calls).toEqual(sends ? [['replaced']] : [])
    onTextChange.mockClear()
    onAttachmentsChange.mockClear()
    await act(async () => arrive([plan]))
    expect(onSubmit).not.toHaveBeenCalled()
    // The words may have been changed in the next box by now.
    expect(onTextChange).not.toHaveBeenCalled()
    expect(onAttachmentsChange).toHaveBeenCalledExactlyOnceWith(
      [expect.objectContaining({ name: 'plan.txt' })],
      { reason: 'attach' },
    )
  },
)

it('leaves it to the queue to say that an edit was not sent', async () => {
  stored.mockReturnValue(new Promise(() => {}))
  const onHeldDropped = vi.fn()
  const onAbandonQueued = vi.fn()
  await render({
    onHeldDropped,
    onAbandonQueued,
    onEditQueued: vi.fn(),
    queuedForEdit: [{ id: 'q', text: 'queued', attachments: [] }],
  })
  await act(async () => editor().view.focus())
  await press('ArrowUp')
  expect(field().textContent).toBe('queued')
  await paste('see it here', 4)
  await click('send message')
  expect(document.querySelector('[role="alert"]')).not.toBeNull()
  await act(async () => root.render(null))
  expect(onAbandonQueued).toHaveBeenCalledTimes(1)
  expect(onHeldDropped).not.toHaveBeenCalled()
})

it('says that a pasted file is gone instead of sending without it', async () => {
  let arrive = (_: null[]) => {}
  stored.mockReturnValue(new Promise((resolve) => (arrive = resolve)))
  await render()
  await paste('see it here', 4)
  await click('send message')
  await act(async () => arrive([null]))
  expect(onSubmit).not.toHaveBeenCalled()
  expect(document.querySelector('[role="alert"]')?.textContent).toContain(
    'gone',
  )
  await click('send message')
  expect(onSubmit).toHaveBeenCalledWith({
    text: 'see it here',
    attachments: [],
  })
})

it.each([
  ['> quoted ', '\nmy answer', '> quoted \n\nmy answer'],
  ['- one ', 'two\n- three\n\nafter', '- one two\n- three\n\nafter'],
  ['1. a\n   more ', 'here\n2. b', '1. a\n   more here\n2. b'],
  ['so **very** bold\n\n# Head ', 'line', 'so **very** bold\n\n# Head line'],
  ['```\ncode\n```\nand ', 'this', '```\ncode\n```\nand this'],
])(
  'pastes a prompt whole, with its file after %j',
  async (before, after, text) => {
    stored.mockResolvedValue([plan])
    await render()
    await paste(before + after, before.length)
    await click('send message')
    expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
      text,
      attachments: [expect.objectContaining({ offset: before.length })],
    })
  },
)

it('takes the place of a pasted file out when the file is gone', async () => {
  stored.mockResolvedValue([null])
  await render()
  await paste('see it here', 4)
  let chips = 0
  editor().state.doc.descendants((node) => {
    if (node.type.name === 'composer-attachment') chips += 1
  })
  expect(chips).toBe(0)
  expect(onTextChange).toHaveBeenLastCalledWith('see it here', undefined)
})

it('puts a file in once the word of an input method is done', async () => {
  await render({ initialText: 'にほ' })
  await compose('start')
  await add('a.png')
  expect(chips()).toEqual([])
  expect(onAttachmentsChange).not.toHaveBeenCalled()
  await compose('end')
  expect(chips()).toEqual(['a.png'])
  expect(onTextChange.mock.lastCall?.[0]).toBe('にほ ')
})

it('takes the files of a pasted prompt in after the word too', async () => {
  let arrive = (_: Attachment[]) => {}
  stored.mockReturnValue(new Promise((resolve) => (arrive = resolve)))
  await render({ initialText: 'にほ' })
  await paste('')
  await compose('start')
  await act(async () => arrive([plan]))
  expect(chips()).toEqual([])
  await compose('end')
  expect(chips()).toEqual(['stored'])
})

it.each([
  ['the word is done', () => compose('end')],
  ['it took too long', (stop: () => void) => act(async () => stop())],
])('holds a send for a file that waits until %s', async (_until, end) => {
  const limit = new AbortController()
  vi.spyOn(AbortSignal, 'timeout').mockReturnValue(limit.signal)
  await render({ initialText: 'にほ' })
  await compose('start')
  await add('a.png')
  await click('send message')
  expect(onSubmit).not.toHaveBeenCalled()
  expect(document.querySelector('[role="alert"]')).not.toBeNull()
  await end(() => limit.abort())
  expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
    text: 'にほ',
    attachments: [expect.objectContaining({ name: 'a.png' })],
  })
  await type('next')
  await click('send message')
  expect(onSubmit).toHaveBeenLastCalledWith({ text: 'next', attachments: [] })
})

it('puts a file in and sends when it cannot wait for the word', async () => {
  vi.spyOn(AbortSignal, 'timeout').mockImplementation(() => {
    throw new Error('no timer')
  })
  await render({ initialText: 'look' })
  await compose('start')
  await add('a.png')
  expect(chips()).toEqual(['a.png'])
  await click('send message')
  expect(onSubmit).toHaveBeenCalledTimes(1)
  expect(onSubmit.mock.lastCall![0].attachments).toHaveLength(1)
})

it('goes out with the finished word when it was sent in the middle of it', async () => {
  await render({ initialText: 'にほ' })
  await compose('start')
  await add('a.png')
  await click('send message')
  await act(async () => {
    editor().view.dispatch(editor().state.tr.insertText('日本', 1, 3))
  })
  expect(onSubmit).not.toHaveBeenCalled()
  expect(document.querySelector('[role="alert"]')).not.toBeNull()
  await compose('end')
  expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
    text: '日本',
    attachments: [expect.objectContaining({ name: 'a.png' })],
  })
})

it('stores a file again that an undo brings back', async () => {
  const file = new File(['abc'], 'shot.png', { type: 'image/png' })
  const shot = {
    ...plan,
    id: 'shot',
    name: 'shot.png',
    type: 'image/png',
    file,
  }
  await render({
    initialText: 'look',
    initialAttachments: [{ ...shot, attachmentId: 'a_shot' }],
  })
  await act(async () => {
    const { state, view } = editor()
    state.doc.descendants((node, pos) => {
      if (node.type.name === 'composer-attachment') {
        view.dispatch(state.tr.delete(pos, pos + node.nodeSize))
      }
    })
  })
  expect(onAttachmentsChange).toHaveBeenLastCalledWith([], { reason: 'remove' })
  await act(async () => void editor().commands.undo())
  expect(chips()).toEqual(['shot'])
  // Taking it out released its stored copy: the old id points at nothing.
  expect(onAttachmentsChange).toHaveBeenLastCalledWith([shot], {
    reason: 'attach',
  })
})

it('keeps files in the order they were added, and a send for all', async () => {
  const done: Array<() => void> = []
  readFiles.mockImplementation(
    (files: File[]) =>
      new Promise((resolve) => done.push(() => resolve(files.map(asRead)))),
  )
  await render({ initialText: 'look' })
  await add('a.png')
  await add('b.png')
  await click('send message')
  await act(async () => done[1]())
  expect(chips()).toEqual([])
  expect(onSubmit).not.toHaveBeenCalled()
  await act(async () => done[0]())
  expect(onSubmit).toHaveBeenCalledTimes(1)
  const { attachments } = onSubmit.mock.lastCall![0]
  expect(attachments.map((file: Attachment) => file.name)).toEqual([
    'a.png',
    'b.png',
  ])
})

it('keeps the order of files that wait for the same word', async () => {
  await render({ initialText: 'にほ' })
  await compose('start')
  await add('a.png')
  await add('b.png')
  await compose('end')
  expect(chips()).toEqual(['a.png', 'b.png'])
})

/** What the chips are called, as they stand in the draft. */
const names = () =>
  [...document.querySelectorAll('[data-attachment-node]')].map(
    (chip) => chip.textContent,
  )

// The agent gets the files in this order; a picture is called by its name.
it.each(['look here', ''])(
  'names pictures and hands them over by where they stand: %j',
  async (initialText) => {
    await render({ initialText })
    await add('a.png')
    await act(async () => editor().commands.setTextSelection(1))
    await add('b.png')
    expect(names()).toEqual(['b.png', 'a.png'])
    await click('send message')
    const { attachments } = onSubmit.mock.lastCall![0]
    expect(attachments.map((file: Attachment) => file.name)).toEqual([
      'b.png',
      'a.png',
    ])
  },
)

it('tells files of one name apart, also after an undo, and takes the name they are kept under', async () => {
  let count = 0
  readFiles.mockImplementation(async (files: File[]) =>
    files.map((file) => ({ ...asRead(file), id: `file ${++count}` })),
  )
  await render()
  await add('image.png')
  await add('image.png')
  expect(names()).toEqual(['image.png', 'image-2.png'])

  await act(async () => {
    const { state, view } = editor()
    view.dispatch(closeHistory(state.tr.delete(1, 2)))
  })
  expect(names()).toEqual(['image-2.png'])
  readFiles.mockImplementation(async (files: File[]) => files.map(asRead))
  await act(async () => void editor().commands.undo())
  expect(names()).toEqual(['image.png', 'image-2.png'])

  // The chat already had an `image-2.png`.
  const [files] = onAttachmentsChange.mock.lastCall as [Attachment[]]
  const second = files.find((file) => file.name === 'image-2.png')!
  const kept = { ...second, attachmentId: 'a_2', name: 'image-3.png' }
  await render({ syncedAttachments: [kept] })
  expect(names()).toEqual(['image.png', 'image-3.png'])
})

it.each([undefined, 0])(
  'gives a pasted file a name of its own, at offset %j',
  async (offset) => {
    stored.mockResolvedValue([{ ...plan, id: 'pasted' }])
    await render({ initialText: 'read', initialAttachments: [plan] })
    await paste('and', offset)
    expect(names().sort()).toEqual(['plan-2.txt', 'plan.txt'])
  },
)

it.each([undefined, 'a_1'])(
  'names a file an undo brings back beside another, stored as %j',
  async (attachmentId) => {
    let arrive = (_: Attachment[]) => {}
    stored.mockReturnValue(new Promise((resolve) => (arrive = resolve)))
    await render({
      initialText: 'read',
      initialAttachments: [{ ...plan, attachmentId }],
    })
    await paste('and ', 0)
    const { state, view } = editor()
    let at = -1
    state.doc.descendants((node, pos) => {
      if (node.attrs.id === plan.id) at = pos
    })
    await act(async () =>
      view.dispatch(closeHistory(state.tr.delete(at, at + 1))),
    )
    await act(async () => arrive([{ ...plan, id: 'pasted' }]))
    expect(names()).toEqual(['plan.txt'])
    await act(async () => void editor().commands.undo())
    expect(names().sort()).toEqual(['plan-2.txt', 'plan.txt'])
  },
)

it('copies files in the order they stand in', async () => {
  await render({ initialText: 'look' })
  await add('a.png')
  await act(async () => editor().commands.setTextSelection(1))
  await add('b.png')
  await act(async () => editor().commands.selectAll())
  const data = new Map<string, string>()
  const event = Object.assign(new Event('copy', { cancelable: true }), {
    clipboardData: {
      setData: (type: string, value: string) => data.set(type, value),
    },
  })
  await act(async () => void field().dispatchEvent(event))
  const { attachments } = JSON.parse(data.get('application/x-iii-prompt')!)
  expect(attachments.map((file: Attachment) => file.name)).toEqual([
    'b.png',
    'a.png',
  ])
})

it('says that a file cannot be read, and holds up nothing after it', async () => {
  let fail = () => {}
  readFiles.mockReturnValueOnce(
    new Promise((_, reject) => (fail = () => reject(new Error('unreadable')))),
  )
  await render({ initialText: 'look' })
  await add('a.png')
  await click('send message')
  await act(async () => fail())
  expect(onSubmit).not.toHaveBeenCalled()
  expect(document.querySelector('[role="alert"]')?.textContent).toContain(
    'gone',
  )
  await add('b.png')
  expect(chips()).toEqual(['b.png'])
  await click('send message')
  expect(onSubmit).toHaveBeenCalledTimes(1)
  expect(onSubmit.mock.lastCall![0].attachments).toHaveLength(1)
})

it('leaves a file that waits to its own chat when another is opened', async () => {
  await render({ initialText: 'にほ' })
  await compose('start')
  await add('a.png')
  await act(async () => root.render(null))
  expect(onAttachmentsChange).toHaveBeenCalledExactlyOnceWith(
    [expect.objectContaining({ name: 'a.png' })],
    { reason: 'attach' },
  )
  expect(onSubmit).not.toHaveBeenCalled()
  await render({ initialText: 'another chat' })
  expect(chips()).toEqual([])
  await click('send message')
  expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
    text: 'another chat',
    attachments: [],
  })
})

it('expands a skill whose list arrives after it was typed', async () => {
  let answer = (_: Array<Partial<SkillEntry>>) => {}
  skills.mockReturnValue(new Promise((resolve) => (answer = resolve)))
  await render()
  await type('/skill:late-one')
  await type(' ')
  await act(async () => answer([{ id: 'late-one', title: 'Late one' }]))
  await click('send message')
  const { text } = onSubmit.mock.lastCall![0]
  expect(await expandSlashInvocations(text, new Set(['late-one']))).toEqual([
    expect.objectContaining({ status: 'attached' }),
  ])
})

const PAGE = [
  { command: '/tidy', description: 'Tidy up', run: vi.fn() },
  { command: '/later', description: 'Later', disabled: 'Not in this chat.' },
  { command: '/model', description: 'Pick one', anywhere: true, run: vi.fn() },
]

it("runs the chat's own command at once, and only its letters go", async () => {
  await render({ slashCommands: PAGE })
  await type('/ti')
  expect(rows()).toEqual(['/tidyTidy up'])
  await press('Enter')
  expect(PAGE[0].run).toHaveBeenCalledOnce()
  expect(editor().getText()).toBe('')
  expect(onSubmit).not.toHaveBeenCalled()
})

it('lists what cannot run now with its reason, and does not pick it', async () => {
  await render({ slashCommands: PAGE })
  await type('/later')
  expect(rows()).toEqual(['/laterNot in this chat.'])
  await press('Enter')
  expect(editor().getText()).toBe('/later')
  expect(onSubmit).not.toHaveBeenCalled()
})

it('offers behind other words only what does something there', async () => {
  // The list from the test before is old by now, so it is read again.
  const later = Date.now() + 60_000
  vi.spyOn(Date, 'now').mockReturnValue(later)
  skills.mockResolvedValue([{ id: 'tidy-code', title: 'Tidy code' }])
  await render({ slashCommands: PAGE })
  await type('first')
  await press('Enter', { shiftKey: true })
  await type('/')
  const names = rows().join(' ')
  expect(names).toContain('/model')
  expect(names).toContain('tidy-code')
  expect(names).not.toMatch(/tidyTidy|compact|later/)
  vi.mocked(Date.now).mockRestore()
})

it('says when no command matches, and Enter sends it as text', async () => {
  await render({ slashCommands: PAGE })
  await type('/nothing-like-it')
  expect(rows()).toEqual([])
  expect(document.querySelector('[data-composer-menu]')?.textContent).toContain(
    'It goes out as text.',
  )
  await press('Enter')
  expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
    text: '/nothing-like-it',
    attachments: [],
  })
})

it('closes the menu with the draft it belonged to', async () => {
  await render({ functionEntries: [{ id: 'engine::echo', description: '' }] })
  await type('thanks @engine')
  expect(rows()).toHaveLength(1)
  await click('send message')
  expect(rows()).toEqual([])
  await type('/comp')
  await press('Escape')
  await press('Enter')
  await type('/')
  expect(rows().length).toBeGreaterThan(0)
})

it('reads the functions when the @ menu opens, and Enter waits for them', async () => {
  functions.load.mockClear()
  functions.loading.mockReturnValue(true)
  try {
    await render()
    await type('use ')
    expect(functions.load).not.toHaveBeenCalled()
    await type('@shell::ex')
    expect(functions.load).toHaveBeenCalled()
    expect(document.body.textContent).toContain('Loading functions…')
    await press('Enter')
    expect(onSubmit).not.toHaveBeenCalled()
  } finally {
    functions.loading.mockReturnValue(false)
  }
  await type('ec')
  await press('Enter')
  expect(onSubmit).toHaveBeenCalledTimes(1)
})

it('Enter sends a sentence with :: in it, also while the functions load', async () => {
  functions.loading.mockReturnValue(true)
  try {
    await render()
    await type('@bob please check std::vec')
    await press('Enter')
    expect(onSubmit).toHaveBeenCalledTimes(1)
  } finally {
    functions.loading.mockReturnValue(false)
  }
})

it('picks with the chord that sends while a menu is open', async () => {
  await render({ functionEntries: [{ id: 'engine::echo', description: '' }] })
  await type('use @engine')
  await press('Enter', { ctrlKey: true, metaKey: true })
  expect(onSubmit).not.toHaveBeenCalled()
  expect(onTextChange).toHaveBeenLastCalledWith(
    'use @fn(engine::echo) ',
    undefined,
  )
})

it('goes on at the first new row after "more"', async () => {
  const functionEntries = Array.from({ length: 25 }, (_, i) => ({
    id: `demo::f${String(i).padStart(2, '0')}`,
    description: '',
  }))
  await render({ functionEntries })
  await type('@demo')
  const first = rows()
  await press('ArrowUp')
  expect(active()).toBe(first.at(-1))
  await press('Enter')
  expect(rows().length).toBeGreaterThan(first.length)
  expect(active()).toBe(rows()[first.length - 1])
})

it('asks again for the lists workers offer when a menu opens', async () => {
  providers.mockRejectedValue(new Error('not there yet'))
  await render()
  const before = providers.mock.calls.length
  await type('see @')
  expect(providers.mock.calls.length).toBeGreaterThan(before)
})

it('uses a decided send up, also when Enter was held', async () => {
  const claimDraftSend = vi.fn(() => 'hello')
  await render({
    initialText: 'hello',
    holdSubmit: true,
    submitBlocked: true,
    claimDraftSend,
  })
  await press('Enter')
  expect(claimDraftSend).not.toHaveBeenCalled()
  await render({ initialText: 'hello', claimDraftSend })
  expect(onSubmit).toHaveBeenCalledTimes(1)
  expect(claimDraftSend).toHaveBeenCalledTimes(1)
})

it('leaves a draft that is only a file alone when a queue is browsed', async () => {
  await render({
    initialAttachments: [plan],
    onEditQueued: vi.fn(),
    queuedForEdit: [{ id: 'q', text: 'queued', attachments: [] }],
  })
  await act(async () => editor().commands.setTextSelection(3))
  await act(async () => {
    editor().view.dispatch(editor().state.tr.delete(2, 3))
  })
  await press('ArrowUp')
  expect(field().textContent).not.toContain('queued')
  expect(document.querySelector('[data-attachment-node]')).not.toBeNull()
})

it('keeps a reply whole that a page hands over line by line', async () => {
  const lines = ['', '> Side chat', '', '```js', 'a()', '', 'b()', '```', 'end']
  await render({ initialText: 'mine' })
  await act(async () => {
    for (const line of lines) insertIntoComposer(line, { focus: false })
  })
  expect(onTextChange).toHaveBeenLastCalledWith(
    ['mine', ...lines].join('\n'),
    undefined,
  )
})

it.each([
  ['pears', '- 5', 'pears - 5 '],
  ['pears', '- milk\n- bread', 'pears\n - milk\n- bread '],
  [' ', '- 5', ' \n- 5 '],
])('to %j a page adds %j behind it', async (initialText, text, all) => {
  await render({ initialText })
  await act(async () => insertIntoComposer(text, { inline: true }))
  expect(onTextChange).toHaveBeenLastCalledWith(all, undefined)
})

it('sends an answer alone that comes right after text for the draft', async () => {
  const waits = { submitBlocked: true, holdSubmit: true }
  await render(waits)
  await act(async () => {
    insertIntoComposer('a pick')
    insertIntoComposer('the answer', { submit: true })
  })
  await render()
  expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
    text: 'the answer',
    attachments: [],
  })
  expect(onTextChange).toHaveBeenLastCalledWith('a pick', undefined)
})

it("shows Claude Code's own mode in place of iii's", async () => {
  await render()
  expect(button('approval mode')).not.toBeNull()
  await render({
    permissionNote: claudeCodePermissions('bypassPermissions', null),
  })
  expect(button('approval mode')).toBeNull()
  expect(
    document.querySelector('[aria-label^="Permissions: Skips prompts"]'),
  ).not.toBeNull()
})

it('offers no choice of a mode this console may not change, and says why', async () => {
  const lockedReason = 'Not in the list.'
  const ask = vi.fn()
  await render({
    permissionModeLocked: lockedReason,
    onReadPermissionMode: ask,
  })
  expect(button('approval mode')).toBeNull()
  expect(ask).not.toHaveBeenCalled()
  await click('approval mode: Manual, locked')
  expect(document.body.textContent).toContain(lockedReason)
  // It may hold no longer.
  expect(ask).toHaveBeenCalledOnce()
})

it('keeps the keyboard where the lock and the choice of a mode change places', async () => {
  await render()
  await act(async () => button('approval mode').focus())
  await render({ permissionModeLocked: 'Not in the list.' })
  expect(document.activeElement).toBe(button('approval mode: Manual, locked'))
  await render()
  expect(document.activeElement).toBe(button('approval mode'))
  // And takes it from nobody.
  await act(async () => editor().view.focus())
  await render({ permissionModeLocked: 'Not in the list.' })
  expect(document.activeElement).toBe(field())
})

it('gives the reason in a tooltip or in its popover, never in both', async () => {
  const lockedReason = 'Not in the list.'
  await render({ permissionModeLocked: lockedReason })
  const lock = button('approval mode: Manual, locked')
  const point = () =>
    act(async () => {
      for (const type of ['pointerenter', 'mouseenter'])
        lock.dispatchEvent(new MouseEvent(type))
      lock.dispatchEvent(new MouseEvent('mousemove', { bubbles: true }))
      await new Promise((resolve) => setTimeout(resolve, 20))
    })
  const tooltip = () => document.querySelector('[data-slot="tooltip-content"]')
  await point()
  expect(tooltip()?.textContent).toContain(lockedReason)
  await click('approval mode: Manual, locked')
  await act(async () => {
    lock.dispatchEvent(new MouseEvent('mouseleave'))
  })
  await point()
  expect(document.body.textContent?.split(lockedReason)).toHaveLength(2)
  expect(tooltip()).toBeNull()
})

it('shows the lock beside the mode, and keeps it when the word goes', async () => {
  await render({ permissionModeLocked: 'Not in the list.' })
  const lock = button('approval mode: Manual, locked')
  // Manual's own icon is a lock as well: one more says that it is one.
  const icons = [...lock.querySelectorAll('svg')]
  expect(icons).toHaveLength(2)
  expect(lock.querySelector('[data-slot="select-label"]')?.textContent).toBe(
    'Manual',
  )
  expect(icons.some((icon) => icon.dataset.slot)).toBe(false)
})

it('does not come back with the question about Full when the lock lifts', async () => {
  await render()
  await act(async () => button('approval mode').click())
  await act(async () =>
    [...document.querySelectorAll<HTMLElement>('[role="option"]')]
      .find((option) => option.textContent?.includes('Full'))
      ?.click(),
  )
  const asks = () => document.body.textContent?.includes('Enable full')
  expect(asks()).toBe(true)
  await render({ permissionModeLocked: 'Not in the list.' })
  expect(asks()).toBe(false)
  await render()
  expect(asks()).toBe(false)
})

it('on a phone says why the mode cannot be changed, and lets nobody pick', async () => {
  phone = true
  const lockedReason = 'Not in the list.'
  const ask = vi.fn()
  await render({
    permissionModeLocked: lockedReason,
    onReadPermissionMode: ask,
  })
  await act(async () => field().focus())
  await click('Permissions: Manual')
  expect(ask).toHaveBeenCalledOnce()
  expect(document.querySelector('[role="dialog"]')?.textContent).toContain(
    lockedReason,
  )
  const choices = [
    ...document.querySelectorAll<HTMLInputElement>('[role="dialog"] input'),
  ]
  expect(choices.map((choice) => choice.disabled)).toEqual([true, true, true])
})

it('on a phone leaves the question about Full when the mode gets locked', async () => {
  phone = true
  await render()
  await act(async () => field().focus())
  await click('Permissions: Manual')
  await act(async () =>
    document.querySelector<HTMLElement>('input[value="full"]')?.click(),
  )
  const sheet = () => document.querySelector('[role="dialog"]')?.textContent
  expect(sheet()).toContain('Enable full')
  await render({ permissionModeLocked: 'Not in the list.' })
  expect(sheet()).not.toContain('Enable full')
  expect(sheet()).toContain('Not in the list.')
})
