// @vitest-environment jsdom
import type { LexicalEditor } from 'lexical'
import { Activity, act, type ComponentProps } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { insertIntoComposer } from '@/lib/composer-insert'
import { Composer } from './Composer'
import { loadEditorText } from './LexicalShell'

const PROMPT = 'Why five attempts and not eight?'

let root: Root | null = null

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  root = createRoot(document.body.appendChild(document.createElement('div')))
})

afterEach(async () => {
  if (root) await act(async () => root?.unmount())
  root = null
  document.body.innerHTML = ''
})

async function render(
  onSubmit: () => void,
  {
    submitBlocked = false,
    holdSubmit = false,
    isStreaming = false,
    model = 'anthropic::claude-sonnet-5-5' as string | null,
    catalogLoading = false,
    /** `null`: the chat does not know it yet. */
    harness = 'iii' as string | null,
    hidden = false,
    workingDir = '/work/pears' as string | null,
    initialText = PROMPT,
    chat = 'a',
    more = {} as Partial<ComponentProps<typeof Composer>>,
    ...queue
  }: Pick<
    ComponentProps<typeof Composer>,
    | 'submitBlocked'
    | 'isStreaming'
    | 'holdSubmit'
    | 'dropHeld'
    | 'dropHeldSubmit'
    | 'onHeldDropped'
    | 'queuedForEdit'
    | 'onEditQueued'
    | 'initialAttachments'
    | 'followUp'
  > & {
    model?: string | null
    catalogLoading?: boolean
    harness?: string | null
    hidden?: boolean
    workingDir?: string | null
    initialText?: string
    chat?: string
    more?: Partial<ComponentProps<typeof Composer>>
  } = {},
) {
  await act(async () =>
    root?.render(
      <Activity mode={hidden ? 'hidden' : 'visible'}>
        <Composer
          key={chat}
          model={model}
          catalogLoading={catalogLoading}
          harness={harness ?? undefined}
          modelOptions={[]}
          permissionMode="manual"
          thinkingLevel="default"
          onModelChange={vi.fn()}
          onThinkingLevelChange={vi.fn()}
          onPermissionModeChange={vi.fn()}
          onSubmit={onSubmit}
          initialText={initialText}
          workingDir={workingDir}
          submitBlocked={submitBlocked}
          holdSubmit={holdSubmit}
          isStreaming={isStreaming}
          queueWhileStreaming
          {...queue}
          {...more}
        />
      </Activity>,
    ),
  )
}

const pressEnter = (modifiers: KeyboardEventInit = {}) =>
  press('Enter', modifiers)
async function press(
  key: 'Enter' | 'ArrowUp',
  modifiers: KeyboardEventInit = {},
) {
  const editor = document.querySelector<HTMLElement>('[contenteditable="true"]')
  expect(editor).not.toBeNull()
  await act(async () => {
    editor?.dispatchEvent(
      new KeyboardEvent('keydown', {
        key,
        code: key,
        keyCode: key === 'Enter' ? 13 : 38,
        bubbles: true,
        cancelable: true,
        ...modifiers,
      }),
    )
  })
}

function lexical() {
  const editor = document.querySelector('[contenteditable="true"]') as
    | (HTMLElement & { __lexicalEditor: LexicalEditor })
    | null
  if (!editor) throw new Error('no editor')
  return editor.__lexicalEditor
}

/** The person changes the draft to `text`. */
async function edit(text: string) {
  await act(async () => {
    loadEditorText(lexical(), text)
    await Promise.resolve()
  })
}

// These tests run on the rich composer too (`like-classic`), which never waits
// behind another workspace.
const onRich = '__lexicalEditor' in HTMLElement.prototype
const classicOnly = { describe: describe.skipIf(onRich), it: it.skipIf(onRich) }

describe('an Enter while the chat cannot send yet', () => {
  it('sends at once when nothing blocks it', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit)
    await pressEnter()
    expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
      text: PROMPT,
      attachments: [],
    })
  })

  it('is held while the transcript loads, then sent once', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, { submitBlocked: true, holdSubmit: true })
    await pressEnter()
    expect(onSubmit).not.toHaveBeenCalled()
    // The text stays in the editor until it goes.
    expect(document.body.textContent).toContain(PROMPT)

    await render(onSubmit)
    expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
      text: PROMPT,
      attachments: [],
    })
    await render(onSubmit, { submitBlocked: true, holdSubmit: true })
    await render(onSubmit)
    expect(onSubmit).toHaveBeenCalledOnce()
  })

  it('is held for a tap on the button too, a phone has no other way', async () => {
    const onSubmit = vi.fn()
    const button = () =>
      document.querySelector<HTMLButtonElement>('[aria-label="send message"]')
    await render(onSubmit, { submitBlocked: true })
    expect(button()?.disabled).toBe(true)

    await render(onSubmit, { submitBlocked: true, holdSubmit: true })
    await act(async () => button()?.click())
    expect(onSubmit).not.toHaveBeenCalled()
    await render(onSubmit)
    expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
      text: PROMPT,
      attachments: [],
    })
  })

  it('still does the opposite when it was asked to', async () => {
    const onSubmit = vi.fn()
    const loading = { submitBlocked: true, holdSubmit: true }
    await render(onSubmit, { ...loading, followUp: 'steer' })
    await pressEnter({ ctrlKey: true })
    expect(onSubmit).not.toHaveBeenCalled()
    await render(onSubmit, { followUp: 'steer' })
    expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
      text: PROMPT,
      attachments: [],
      opposite: true,
    })
  })

  it('is still ignored when the block is not one to wait out', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, { submitBlocked: true })
    await pressEnter()
    await render(onSubmit)
    expect(onSubmit).not.toHaveBeenCalled()
  })

  const loading = { submitBlocked: true, holdSubmit: true }

  it('an edit of a queued message goes back to the queue', async () => {
    const onSubmit = vi.fn()
    const onEditQueued = vi.fn()
    const queue = {
      onEditQueued,
      queuedForEdit: [{ id: 'q1', text: 'the queued one', attachments: [] }],
    }
    await render(onSubmit, queue)
    await edit('')
    await press('ArrowUp')
    expect(document.body.textContent).toContain('the queued one')
    await render(onSubmit, { ...queue, ...loading })
    await press('Enter')
    expect(onEditQueued).not.toHaveBeenCalled()
    await render(onSubmit, queue)
    expect(onEditQueued).toHaveBeenCalledExactlyOnceWith('q1', {
      text: 'the queued one',
      attachments: [],
    })
    expect(onSubmit).not.toHaveBeenCalled()
  })

  it('an edit stays an edit when what it waited for failed', async () => {
    const onSubmit = vi.fn()
    const onEditQueued = vi.fn()
    const onHeldDropped = vi.fn()
    const queue = {
      onEditQueued,
      onHeldDropped,
      dropHeld: 0,
      queuedForEdit: [{ id: 'q1', text: 'the queued one', attachments: [] }],
    }
    await render(onSubmit, queue)
    await edit('')
    await press('ArrowUp')
    await render(onSubmit, { ...queue, ...loading })
    await press('Enter')
    // Failed, and the chat can send again: both in one go.
    await render(onSubmit, { ...queue, dropHeld: 1 })
    expect(onEditQueued).not.toHaveBeenCalled()
    expect(onSubmit).not.toHaveBeenCalled()
    expect(onHeldDropped).toHaveBeenCalledExactlyOnceWith('failed')
    expect(document.body.textContent).toContain('the queued one')
  })

  it('is over when the chat comes into a block that stays', async () => {
    const onSubmit = vi.fn()
    const onHeldDropped = vi.fn()
    await render(onSubmit, { ...loading, onHeldDropped })
    await pressEnter()
    await render(onSubmit, { submitBlocked: true, onHeldDropped })
    expect(onHeldDropped).toHaveBeenCalledExactlyOnceWith('blocked')
    await render(onSubmit, { onHeldDropped })
    expect(onSubmit).not.toHaveBeenCalled()
  })

  it('is over, and said to be, when another box takes its place', async () => {
    const onSubmit = vi.fn()
    const onHeldDropped = vi.fn()
    const loading = { submitBlocked: true, holdSubmit: true }
    await render(onSubmit, { ...loading, onHeldDropped })
    await act(async () => root?.render(null))
    expect(onHeldDropped).not.toHaveBeenCalled()
    await render(onSubmit, { ...loading, onHeldDropped })
    await pressEnter()
    await act(async () => root?.render(null))
    expect(onHeldDropped).toHaveBeenCalledExactlyOnceWith('replaced')
    expect(onSubmit).not.toHaveBeenCalled()
  })

  it('is forgotten when the person goes to another workspace', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, loading)
    await pressEnter()
    await render(onSubmit, { ...loading, hidden: true })
    await render(onSubmit)
    expect(onSubmit).not.toHaveBeenCalled()
    // The text is still there for them to send.
    expect(document.body.textContent).toContain(PROMPT)
  })

  it('stays in the box when what it was for is gone, until the next one', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, loading)
    await pressEnter()
    await render(onSubmit, { dropHeldSubmit: 1 })
    expect(onSubmit).not.toHaveBeenCalled()
    expect(document.body.textContent).toContain(PROMPT)
    await pressEnter()
    expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
      text: PROMPT,
      attachments: [],
    })
  })

  it('does not go into the chat that is opened next', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, loading)
    await pressEnter()
    // ChatPanel gives each chat a view of its own, by its id.
    const other = vi.fn()
    await render(other, { chat: 'b' })
    expect(onSubmit).not.toHaveBeenCalled()
    expect(other).not.toHaveBeenCalled()
  })

  it('stays in the box when the chat has another folder by then', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, loading)
    await pressEnter()
    await render(onSubmit, { ...loading, workingDir: '/home/default' })
    await render(onSubmit, { workingDir: '/home/default' })
    expect(onSubmit).not.toHaveBeenCalled()
    await pressEnter()
    expect(onSubmit).toHaveBeenCalledOnce()
  })

  it('goes when the folder only became known while the chat loaded', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, { ...loading, workingDir: null })
    await pressEnter()
    await render(onSubmit)
    expect(onSubmit).toHaveBeenCalledOnce()
  })

  it('is held for a file without words, and for a click on Send', async () => {
    const plan = { id: 'f', name: 'plan.txt', type: 'text/plain', size: 1 }
    const draft = { initialText: '', initialAttachments: [plan] }
    const onSubmit = vi.fn()
    await render(onSubmit, { ...loading, ...draft })
    const send = document.querySelector<HTMLButtonElement>(
      '[aria-label="send message"]',
    )
    await act(async () => send?.click())
    expect(onSubmit).not.toHaveBeenCalled()
    await render(onSubmit, draft)
    expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
      text: '',
      attachments: [plan],
    })
  })

  classicOnly.it('is forgotten when the person goes to another workspace', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, loading)
    await pressEnter()
    await render(onSubmit, { ...loading, hidden: true })
    await render(onSubmit)
    expect(onSubmit).not.toHaveBeenCalled()
    // The text is still there for them to send.
    expect(document.body.textContent).toContain(PROMPT)
  })

  it('is forgotten once the text is erased', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, loading)
    await pressEnter()
    await edit('')
    await render(onSubmit)
    await edit('W')
    expect(onSubmit).not.toHaveBeenCalled()
  })

  it('does not send words written after it', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, loading)
    await pressEnter()
    await edit(`${PROMPT} Or rather, wh`)
    await render(onSubmit)
    expect(onSubmit).not.toHaveBeenCalled()
    expect(document.body.textContent).toContain('Or rather, wh')
  })

  it('counts again when pressed on the new text', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, loading)
    await pressEnter()
    await edit('Why five?')
    await pressEnter()
    await render(onSubmit)
    expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
      text: 'Why five?',
      attachments: [],
    })
  })

  it('an insert that sends itself is forgotten once it is erased', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, loading)
    await edit('')
    await act(async () => {
      insertIntoComposer('Tree: Pear', { submit: true })
      await new Promise((resolve) => setTimeout(resolve, 0))
    })
    expect(document.body.textContent).toContain('Tree: Pear')
    await edit('')
    await render(onSubmit)
    await edit('W')
    expect(onSubmit).not.toHaveBeenCalled()
  })

  it('an insert that sends itself goes when the chat has loaded', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, loading)
    await edit('')
    await act(async () => {
      insertIntoComposer('Tree: Pear', { submit: true })
      await new Promise((resolve) => setTimeout(resolve, 0))
    })
    await render(onSubmit)
    expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
      text: 'Tree: Pear',
      attachments: [],
    })
  })

  const noModelsYet = { model: null, catalogLoading: true }

  it('is held while the list of models loads, then sent once', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, noModelsYet)
    await pressEnter()
    expect(onSubmit).not.toHaveBeenCalled()
    expect(document.body.textContent).toContain(PROMPT)
    // The list is here, the chat takes its model a moment later.
    await render(onSubmit, { model: null })
    expect(onSubmit).not.toHaveBeenCalled()
    await render(onSubmit)
    expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
      text: PROMPT,
      attachments: [],
    })
  })

  describe('when no model comes', () => {
    beforeEach(() => {
      vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
    })
    afterEach(() => {
      vi.useRealTimers()
    })
    const pass = (ms: number) =>
      act(async () => {
        await vi.advanceTimersByTimeAsync(ms)
      })

    it('goes the usual way a moment after the list, however often the chat renders', async () => {
      const onSubmit = vi.fn()
      await render(onSubmit, noModelsYet)
      await pressEnter()
      for (let i = 0; i < 4; i += 1) {
        await render(() => onSubmit(), { model: null })
        await pass(300)
      }
      expect(onSubmit).toHaveBeenCalledOnce()
    })

    it('goes the usual way when the list does not load at all', async () => {
      const onSubmit = vi.fn()
      await render(onSubmit, noModelsYet)
      await pressEnter()
      await pass(14_000)
      expect(onSubmit).not.toHaveBeenCalled()
      await pass(1_000)
      expect(onSubmit).toHaveBeenCalledOnce()
    })

    it('leaves alone what else waits for a model', async () => {
      const onSubmit = vi.fn()
      await render(onSubmit, noModelsYet)
      await pressEnter()
      await edit('')
      await act(async () => {
        insertIntoComposer('Tree: Pear', { submit: true })
      })
      await render(onSubmit, { model: null })
      await pass(20_000)
      expect(onSubmit).not.toHaveBeenCalled()
      await render(onSubmit)
      expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
        text: 'Tree: Pear',
        attachments: [],
      })
    })
  })

  it('is forgotten when the person picks another harness', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, noModelsYet)
    await pressEnter()
    await render(onSubmit, { ...noModelsYet, harness: 'codex' })
    await render(onSubmit, { harness: 'codex' })
    expect(onSubmit).not.toHaveBeenCalled()
    expect(document.body.textContent).toContain(PROMPT)
  })

  it.each(['iii', 'codex'])(
    'is still held when the chat learns that its harness is %s',
    async (harness) => {
      const onSubmit = vi.fn()
      await render(onSubmit, { ...noModelsYet, harness: null })
      await pressEnter()
      await render(onSubmit, { ...noModelsYet, harness })
      expect(onSubmit).not.toHaveBeenCalled()
      await render(onSubmit, { harness })
      expect(onSubmit).toHaveBeenCalledExactlyOnceWith({
        text: PROMPT,
        attachments: [],
      })
    },
  )

  it('is not sent when the text changed while the models loaded', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, noModelsYet)
    await pressEnter()
    await edit(`${PROMPT} Or rather, wh`)
    await render(onSubmit)
    expect(onSubmit).not.toHaveBeenCalled()
  })

  it('without a model and nothing loading it goes the usual way at once', async () => {
    const onSubmit = vi.fn()
    await render(onSubmit, { model: null })
    await pressEnter()
    expect(onSubmit).toHaveBeenCalledOnce()
  })
})

it('leaves the button to Stop while what is written cannot be queued', async () => {
  const button = (label: string) =>
    document.querySelector(`button[aria-label="${label}"]`)
  await render(vi.fn(), { isStreaming: true, submitBlocked: true })
  expect(button('stop generating')).not.toBeNull()
  await render(vi.fn(), { isStreaming: true })
  expect(button('stop generating')).toBeNull()
})

classicOnly.describe('going to another workspace and back', () => {
  it('keeps what is written after a message was sent', async () => {
    const onSubmit = vi.fn()
    const onTextChange = vi.fn()
    const more = { onTextChange }
    await render(onSubmit, { more })
    await pressEnter()
    expect(onSubmit).toHaveBeenCalledOnce()
    await edit('And the next')
    onTextChange.mockClear()
    await render(onSubmit, { hidden: true, more })
    await render(onSubmit, { more })
    expect(document.body.textContent).toContain('And the next')
    // Nor is the draft the chat keeps emptied.
    expect(onTextChange).not.toHaveBeenCalledWith('')
  })

  it('leaves a draft from another device alone when it only takes the caret', async () => {
    const onTextChange = vi.fn()
    await render(vi.fn(), { more: { initialText: undefined, onTextChange } })
    // An empty editor somebody has been in; the first change is never reported.
    await edit('')
    onTextChange.mockClear()
    await act(async () => {
      lexical().focus()
      await new Promise((resolve) => setTimeout(resolve, 0))
    })
    expect(onTextChange).not.toHaveBeenCalled()
    // jsdom cannot place a caret in text.
    await act(async () => lexical().blur())
    await edit('My own')
    expect(onTextChange).toHaveBeenLastCalledWith('My own')
  })

  it('cannot wait with a queued message in the editor', async () => {
    const onSubmit = vi.fn()
    const queuedForEdit = [{ id: 'q1', text: 'Queued', attachments: [] }]
    const cantWait = () => document.querySelector('[data-unmount-when-left]')
    await render(onSubmit, { more: { queuedForEdit } })
    await edit('')
    expect(cantWait()).toBeNull()
    await render(onSubmit, {
      more: { queuedForEdit, editQueuedRequest: { id: 'q1', nonce: 1 } },
    })
    expect(document.body.textContent).toContain('Queued')
    expect(cantWait()).not.toBeNull()
  })
})
