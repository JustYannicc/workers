// @vitest-environment jsdom
import {
  $createNodeSelection,
  $getRoot,
  $getSelection,
  $isRangeSelection,
  $isTextNode,
  $setSelection,
  type LexicalEditor,
  UNDO_COMMAND,
} from 'lexical'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { CHAT_DRAG_MIME, startChatDrag } from '@/lib/chat-drag'
import { chatLink } from '@/lib/chat-link'
import { fixtureMentionRuntime } from '@/lib/mentions/fixtures'
import { iiiMentionRuntime, setMentionRuntime } from '@/lib/mentions/runtime'
import { Composer } from './Composer'

/** A chat from the chat list (or a file) let go anywhere on the open chat. */

const HERE = 'console-here'
const OTHER = 'console-7d1e'
const CHIP = `@session(id="${OTHER}")`
const titles: Record<string, string> = {
  [HERE]: 'this chat',
  [OTHER]: 'investigate flaky login test',
}

let root: Root
const onTextChange = vi.fn()
const onAttachmentsChange = vi.fn()

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  // jsdom has no clipboard events.
  vi.stubGlobal('ClipboardEvent', class extends Event {})
  // jsdom has no layout; Lexical measures the caret it scrolls to.
  if (!('getBoundingClientRect' in Range.prototype)) {
    Object.defineProperty(Range.prototype, 'getBoundingClientRect', {
      configurable: true,
      value: () => new DOMRect(),
    })
  }
  onTextChange.mockReset()
  onAttachmentsChange.mockReset()
  setMentionRuntime(fixtureMentionRuntime)
  root = createRoot(document.body.appendChild(document.createElement('div')))
})

afterEach(async () => {
  await act(async () => root.unmount())
  window.dispatchEvent(new Event('dragend'))
  document.body.innerHTML = ''
  setMentionRuntime(iiiMentionRuntime)
  vi.unstubAllGlobals()
})

const later = () => new Promise((resolve) => setTimeout(resolve, 20))

const render = (props: Partial<React.ComponentProps<typeof Composer>> = {}) =>
  act(async () => {
    root.render(
      <section data-chat-session-id={HERE}>
        <p data-transcript="">an earlier message</p>
        <Composer
          model="openai::gpt-6-astra"
          modelOptions={[]}
          permissionMode="manual"
          thinkingLevel="default"
          onModelChange={vi.fn()}
          onThinkingLevelChange={vi.fn()}
          onPermissionModeChange={vi.fn()}
          onSubmit={vi.fn()}
          onTextChange={onTextChange}
          onAttachmentsChange={onAttachmentsChange}
          sessionId={HERE}
          chatTitle={(id) => titles[id]}
          {...props}
        />
      </section>,
    )
    // The mention providers load.
    await later()
  })

const editable = () =>
  document.querySelector('[contenteditable]') as HTMLElement & {
    __lexicalEditor: LexicalEditor
  }
const chip = () => document.querySelector('[data-worker-mention="session"]')

const update = (change: () => void) =>
  act(async () => {
    editable().__lexicalEditor.update(change)
    await later()
  })

/** Select from `start` to `end` in the draft's first words. */
const select = (start: number, end = start) =>
  update(() => {
    const words = $getRoot().getFirstDescendant()
    if ($isTextNode(words)) words.select(start, end)
  })

/** One drag over the transcript: every event of it shares the transfer. */
function drag(data: Record<string, string>, files: File[] = []) {
  const dataTransfer = {
    types: [...Object.keys(data), ...(files.length > 0 ? ['Files'] : [])],
    files,
    dropEffect: 'copy',
    setData: (type: string, value: string) => {
      data[type] = value
    },
    getData: (type: string) => data[type] ?? '',
  }
  const fire = async (type: string) => {
    const event = new MouseEvent(type, { bubbles: true, cancelable: true })
    Object.defineProperty(event, 'dataTransfer', { value: dataTransfer })
    await act(async () => {
      document.querySelector('[data-transcript]')?.dispatchEvent(event)
      await later()
    })
    return event
  }
  return { dataTransfer, fire }
}

/** The whole gesture, as a row of the chat list starts it. */
async function dropChat(id: string) {
  const { dataTransfer, fire } = drag({ [CHAT_DRAG_MIME]: id })
  startChatDrag(dataTransfer as unknown as DataTransfer, id)
  await fire('dragenter')
  const over = await fire('dragover')
  const words = document.body.textContent ?? ''
  const drop = await fire('drop')
  return { over, drop, words, dropEffect: dataTransfer.dropEffect }
}

it('makes the chip of a dropped chat and leaves the draft alone', async () => {
  await render({ initialText: 'compare this with' })
  const { words, dropEffect } = await dropChat(OTHER)
  expect(dropEffect).toBe('copy')
  expect(words).toContain('drop to mention this chat')
  expect(chip()?.getAttribute('data-mention-id')).toBe(OTHER)
  expect(chip()?.textContent).toContain('investigate flaky login test')
  expect(onTextChange).toHaveBeenLastCalledWith(`compare this with ${CHIP} `)
  expect(document.body.textContent).not.toContain('drop to mention')
})

it('puts the chip into an empty box', async () => {
  await render()
  await dropChat(OTHER)
  expect(onTextChange).toHaveBeenLastCalledWith(`${CHIP} `)
})

it('goes in at the caret, which ends up behind it, in the focused box', async () => {
  await render({ initialText: 'compare with that' })
  await select('compare '.length)
  const focus = vi.spyOn(editable().__lexicalEditor, 'focus')
  await dropChat(OTHER)
  expect(onTextChange).toHaveBeenLastCalledWith(`compare ${CHIP} with that`)
  expect(focus).toHaveBeenCalledOnce()
  await update(() => {
    const selection = $getSelection()
    if ($isRangeSelection(selection)) selection.insertText('and ')
  })
  expect(onTextChange).toHaveBeenLastCalledWith(`compare ${CHIP} and with that`)
})

it('keeps selected words', async () => {
  await render({ initialText: 'compare that' })
  await select(0, 'compare'.length)
  await dropChat(OTHER)
  expect(onTextChange).toHaveBeenLastCalledWith(`compare ${CHIP}  that`)
})

it('is one step to undo', async () => {
  await render({ initialText: 'compare with' })
  await select('compare with'.length)
  await dropChat(OTHER)
  expect(chip()).not.toBeNull()
  await act(async () => {
    editable().__lexicalEditor.dispatchCommand(UNDO_COMMAND, undefined)
    await later()
  })
  expect(chip()).toBeNull()
  expect(onTextChange).toHaveBeenLastCalledWith('compare with')
})

it('mentions a chat again, as the @ menu does', async () => {
  await render()
  await dropChat(OTHER)
  await dropChat(OTHER)
  expect(onTextChange).toHaveBeenLastCalledWith(`${CHIP} ${CHIP} `)
})

it.each([
  ['the chat itself', HERE, {}],
  ['a chat nobody knows', 'console-gone', {}],
  ['a blocked box', OTHER, { blocked: true }],
  ['a box locked by its turn', OTHER, { isStreaming: true }],
  ['a box without a chat list', OTHER, { chatTitle: undefined }],
] as const)('does nothing for %s', async (_, id, props) => {
  await render({ initialText: 'half a thought', ...props })
  const { over, drop, words, dropEffect } = await dropChat(id)
  expect(dropEffect).toBe('none')
  expect(words).not.toContain('drop to mention')
  // Claimed all the same: neither the editor nor the browser acts on it.
  expect(over.defaultPrevented).toBe(true)
  expect(drop.defaultPrevented).toBe(true)
  expect(chip()).toBeNull()
  expect(editable().textContent).toBe('half a thought')
  expect(onTextChange).not.toHaveBeenCalled()
})

it('does nothing while no worker offers @session', async () => {
  setMentionRuntime({ ...fixtureMentionRuntime, listProviders: async () => [] })
  await render()
  const { words, dropEffect } = await dropChat(OTHER)
  expect(dropEffect).toBe('none')
  expect(words).not.toContain('drop to mention')
  expect(chip()).toBeNull()
  expect(onTextChange).not.toHaveBeenCalled()
})

it('still attaches a dropped file', async () => {
  await render()
  const plan = new File(['x'], 'plan.pdf', { type: 'application/pdf' })
  const { fire } = drag({}, [plan])
  await fire('dragenter')
  await fire('dragover')
  expect(document.body.textContent).toContain('drop to attach')
  await fire('drop')
  expect(onAttachmentsChange).toHaveBeenCalledExactlyOnceWith(
    [expect.objectContaining({ name: 'plan.pdf' })],
    { reason: 'attach' },
  )
  expect(chip()).toBeNull()
})

it('leaves a drag of selected text to the browser', async () => {
  await render()
  const { fire } = drag({ 'text/plain': 'a word' })
  expect((await fire('dragover')).defaultPrevented).toBe(false)
  expect((await fire('drop')).defaultPrevented).toBe(false)
  expect(onTextChange).not.toHaveBeenCalled()
})

/** Text pasted into the box, as the browser says it. */
async function paste(text: string) {
  const event = new ClipboardEvent('paste', { bubbles: true, cancelable: true })
  Object.defineProperty(event, 'clipboardData', {
    value: {
      files: [],
      items: [],
      types: ['text/plain'],
      getData: (type: string) => (type === 'text/plain' ? text : ''),
    },
  })
  await act(async () => {
    editable().dispatchEvent(event)
    await later()
  })
}

it('mentions the chat of a pasted link', async () => {
  await render({ initialText: 'compare this with' })
  await select('compare this with'.length)
  await paste(`${chatLink(OTHER)}\n`)
  expect(chip()?.getAttribute('data-mention-id')).toBe(OTHER)
  expect(onTextChange).toHaveBeenLastCalledWith(`compare this with ${CHIP} `)
})

it('is a step of its own to undo, right after typing', async () => {
  await render({ initialText: 'compare' })
  await select('compare'.length)
  await update(() => {
    const selection = $getSelection()
    if ($isRangeSelection(selection)) selection.insertText(' ')
  })
  await update(() => {
    const selection = $getSelection()
    if ($isRangeSelection(selection)) selection.insertText('w')
  })
  const typed = onTextChange.mock.lastCall?.[0]
  await paste(chatLink(OTHER))
  expect(chip()).not.toBeNull()
  await act(async () => {
    editable().__lexicalEditor.dispatchCommand(UNDO_COMMAND, undefined)
    await later()
  })
  expect(chip()).toBeNull()
  expect(onTextChange).toHaveBeenLastCalledWith(typed)
})

it('leaves a link pasted over a chip as it is', async () => {
  await render({ initialText: 'compare' })
  await select('compare'.length)
  await paste(chatLink(OTHER))
  await update(() => {
    const selection = $createNodeSelection()
    const mention = $getRoot()
      .getAllTextNodes()
      .flatMap((node) => node.getPreviousSiblings())
      .find((node) => node.getType() === 'worker-mention')
    if (!mention) throw new Error('no chip to select')
    selection.add(mention.getKey())
    $setSelection(selection)
  })
  await paste(chatLink(OTHER))
  const chips = document.querySelectorAll('[data-worker-mention="session"]')
  expect(chips.length).toBeLessThan(2)
})

it.each([
  ['with other words', `see ${chatLink(OTHER)}`],
  ['to one message', chatLink(OTHER, 'e_1')],
  ['to the chat itself', chatLink(HERE)],
  ['to a chat nobody knows', chatLink('console-gone')],
  ['of another address', `https://example.com/#/chat/${OTHER}`],
])('leaves a link %s as it is', async (_, text) => {
  await render({ initialText: 'x' })
  await select(1)
  await paste(text)
  expect(chip()).toBeNull()
  expect(onTextChange).toHaveBeenLastCalledWith(`x${text}`)
})

it.each([
  ['into a code block', '```\nab\n```', 1, 1],
  ['into inline code', '`ab` there', 1, 1],
  ['over selected words', 'compare that', 0, 7],
])('leaves a link pasted %s as it is', async (_, initialText, from, to) => {
  await render({ initialText })
  await select(from, to)
  await paste(chatLink(OTHER))
  expect(chip()).toBeNull()
  expect(onTextChange.mock.lastCall?.[0]).toContain(chatLink(OTHER))
})
