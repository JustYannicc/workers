// @vitest-environment jsdom
import { act, type ComponentProps, useRef } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { CITE_MIME, type Cite, citeAttachment, citeOf } from '@/lib/cites/cite'
import {
  captureSelection,
  citeOfSelection,
  findSource,
  quoteRange,
} from '@/lib/cites/selection'
import { attachToComposer } from '@/lib/composer-insert'
import type { Attachment, Message as ChatMessage } from '@/types/chat'
import { Composer } from '../Composer'
import { RichComposerFromProps } from '../composer/tiptap/like-classic/props.fixture'
import { Message } from '../Message'
import { ChatCites } from './ChatCites'
import { CiteOpenContext, startCite } from './context'
import { SelectionToolbar } from './SelectionToolbar'

const getSession = vi.hoisted(() => vi.fn())
vi.mock('@/lib/iii-client', async (original) => ({
  ...(await original<object>()),
  getIiiClient: async () => ({}),
}))
vi.mock('@/lib/sessions/api', async (original) => ({
  ...(await original<object>()),
  getSession,
}))

let root: Root
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('matchMedia', (media: string) => ({
    matches: false,
    media,
    addEventListener() {},
    removeEventListener() {},
  }))
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  const rect = new DOMRect(10, 10, 100, 20)
  for (const proto of [Range.prototype, Element.prototype]) {
    Object.assign(proto, {
      getClientRects: () => [rect],
      getBoundingClientRect: () => rect,
    })
  }
  Object.assign(document, { elementFromPoint: () => null })
  root = createRoot(document.body.appendChild(document.createElement('div')))
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
  vi.useRealTimers()
})

const REPLY = `
  <div data-message-row="e_1:0"><p>Use the <b>cache</b> first.</p><p>Then ask the server.</p>
    <div class="chat-code-block"><div class="chat-code-block__head">ts</div><pre>const a = 1</pre></div>
    <button>Copy</button></div>
  <div data-message-row="e_2"><p>Use the server.</p></div>
  <div data-message-row="e_3"><p data-cite="off">token abc</p></div>`
const messages = [
  { id: 'e_1:0', role: 'assistant', content: '', createdAt: 1 },
  { id: 'e_2', role: 'user', content: '', createdAt: 1 },
  { id: 'e_3', role: 'function-call', createdAt: 1 },
] as unknown as ChatMessage[]

function transcript(html = REPLY): HTMLElement {
  const list = document.createElement('div')
  list.dataset.messageList = ''
  list.innerHTML = html
  document.body.append(list)
  return list
}
function select(from: Node, start: number, to: Node, end: number) {
  const range = document.createRange()
  range.setStart(from, start)
  range.setEnd(to, end)
  const selection = document.getSelection()
  selection?.removeAllRanges()
  selection?.addRange(range)
  return selection
}
const textIn = (list: Element, selector: string) =>
  list.querySelector(selector)?.firstChild as Node
const button = (name: string | RegExp) =>
  [...document.querySelectorAll('button')].find((b) =>
    typeof name === 'string'
      ? [b.textContent, b.getAttribute('aria-label')].includes(name)
      : name.test(`${b.textContent} ${b.getAttribute('aria-label')}`),
  )
const wait = (ms = 30) =>
  act(async () => {
    await new Promise((resolve) => setTimeout(resolve, ms))
  })

describe('marked text', () => {
  it('is taken over tags and blocks, without what only belongs to the page', () => {
    const list = transcript()
    const b = textIn(list, 'b')
    const code = textIn(list, 'pre')
    const captured = captureSelection(list, select(b, 0, code, 7))
    expect(captured?.place).toEqual({
      text: 'cache first.\nThen ask the server.\n\nconst a',
      before: 'Use the ',
      after: ' = 1 ',
    })
    const found = captured && citeOfSelection(captured, messages, 's')
    expect(found?.cite.source).toMatchObject({
      kind: 'reply',
      session_id: 's',
      entry_id: 'e_1',
    })
    expect(found?.cite.source).not.toHaveProperty('said_by')
  })

  it('says whose words they are', () => {
    const list = transcript()
    const p = list.querySelector('[data-message-row="e_2"] p')
      ?.firstChild as Node
    const captured = captureSelection(list, select(p, 0, p, 3))
    const found = captured && citeOfSelection(captured, messages, 's')
    expect(found?.cite.source).toMatchObject({ said_by: 'person' })
  })

  it('is nothing across two messages, or in a private card', () => {
    const list = transcript()
    const first = textIn(list, 'b')
    const second = list.querySelector('[data-message-row="e_2"] p')
      ?.firstChild as Node
    expect(captureSelection(list, select(first, 0, second, 3))).toBeNull()
    const secret = textIn(list, '[data-cite="off"]')
    expect(captureSelection(list, select(secret, 0, secret, 9))).toBeNull()
  })

  it('is found again, and in a fork under another id', () => {
    const list = transcript()
    const row = list.querySelector('[data-message-row]') as HTMLElement
    const place = { text: 'ask the', before: 'first. Then ', after: ' server.' }
    expect(quoteRange(row, place)?.toString()).toBe('ask the')
    const cite: Cite = {
      version: 1,
      text: 'ask the',
      source: {
        kind: 'reply',
        session_id: 'other',
        entry_id: 'e_9',
        before: 'first. Then ',
        after: ' server.',
      },
    }
    expect(findSource(list, cite)).toBeNull()
    expect(findSource(list, cite, true)?.source).toBe(row)
    const elsewhere = { ...cite, source: { ...cite.source, before: 'We ' } }
    expect(findSource(list, elsewhere as Cite, true)).toBeNull()
  })
})

describe('the bar', () => {
  const onCite = vi.fn(() => true)
  const onAsk = vi.fn()
  function Bar({ html }: { html: string }) {
    const rootRef = useRef<HTMLDivElement>(null)
    const messagesRef = useRef(messages)
    return (
      <>
        {/* biome-ignore lint/security/noDangerouslySetInnerHtml: a fixture */}
        <div ref={rootRef} dangerouslySetInnerHTML={{ __html: html }} />
        <SelectionToolbar
          rootRef={rootRef}
          sessionId="s"
          messagesRef={messagesRef}
          onCite={onCite}
          onAskInSideChat={onAsk}
        />
      </>
    )
  }
  const show = async (html = REPLY) => {
    onCite.mockClear()
    onAsk.mockClear()
    await act(async () =>
      root.render(<Bar html={`<div data-message-list>${html}</div>`} />),
    )
  }
  const mark = async (selector: string) => {
    const node = textIn(document.body, selector)
    await act(async () => {
      // Marked with the keyboard: a mouse needs a layout.
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Shift' }))
      select(node, 0, node, node.textContent?.length ?? 0)
      document.dispatchEvent(new Event('selectionchange'))
    })
    await wait()
  }

  it('cites what is marked, and goes', async () => {
    await show()
    await mark('b')
    await act(async () => button('Cite in the message')?.click())
    expect(onCite).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ text: 'cache' }),
      expect.objectContaining({ viewport: expect.any(HTMLElement) }),
    )
    expect(document.querySelector('[data-selection-toolbar]')).toBeNull()
    expect(document.getSelection()?.isCollapsed ?? true).toBe(true)
  })

  it('asks in a side chat, and stays while it is cancelled with Escape', async () => {
    await show()
    await mark('b')
    await act(async () => button('Ask in side chat')?.click())
    expect(onAsk).toHaveBeenCalledWith('cache', messages[0])
    await mark('b')
    expect(document.querySelector('[data-selection-toolbar]')).not.toBeNull()
    await act(async () =>
      document.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'Escape', cancelable: true }),
      ),
    )
    expect(document.querySelector('[data-selection-toolbar]')).toBeNull()
  })

  it('is reached with Tab', async () => {
    await show()
    await mark('b')
    await act(async () =>
      document.body.dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 'Tab',
          bubbles: true,
          cancelable: true,
        }),
      ),
    )
    expect(document.activeElement).toBe(button('Cite in the message'))
  })

  it('refuses a quote that is too long, and still copies it', async () => {
    await show(
      `<div data-message-row="e_1:0"><p>${'a'.repeat(8_001)}</p></div>`,
    )
    await mark('p')
    expect(button(/too long/)?.disabled).toBe(true)
    expect(button('Copy')?.disabled).toBe(false)
  })
})

const cite: Cite = {
  version: 1,
  text: 'cache first',
  source: {
    kind: 'reply',
    session_id: 's',
    entry_id: 'e_1',
    before: 'Use the ',
    after: '.',
  },
}

describe.each([
  ['classic', Composer],
  ['rich', RichComposerFromProps],
])('a quote in the %s composer', (_, Shown) => {
  const onSubmit = vi.fn()
  let files: Attachment[]
  let reasons: string[]
  const render = (more: Partial<ComponentProps<typeof Composer>> = {}) => {
    onSubmit.mockReset()
    files = []
    reasons = []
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
            onSubmit={onSubmit}
            onAttachmentsChange={(next, { reason }) => {
              files = next
              reasons.push(reason)
            }}
            {...more}
          />
        </TooltipProvider>,
      ),
    )
  }
  const take = async () => {
    const list = transcript()
    const source = list.querySelector('[data-message-row]') as HTMLElement
    const range = document.createRange()
    range.selectNodeContents(source.querySelector('b') as Node)
    startCite(cite, { source, range, viewport: list })
    await act(async () => {
      attachToComposer([
        new File([JSON.stringify(cite)], 'Quote from a reply', {
          type: CITE_MIME,
        }),
      ])
    })
    await vi.waitFor(async () => {
      await wait()
      if (!field()) throw new Error('no comment box')
    })
  }
  const field = () =>
    document.querySelector<HTMLTextAreaElement>(
      '[data-cite-comment-editor] textarea',
    )
  const write = (text: string) =>
    act(async () => {
      const area = field() as HTMLTextAreaElement
      Object.getOwnPropertyDescriptor(
        HTMLTextAreaElement.prototype,
        'value',
      )?.set?.call(area, text)
      area.dispatchEvent(new Event('input', { bubbles: true }))
    })
  const key = (init: KeyboardEventInit) =>
    act(async () => {
      field()?.dispatchEvent(
        new KeyboardEvent('keydown', {
          bubbles: true,
          cancelable: true,
          ...init,
        }),
      )
    })
  const chips = () => document.querySelectorAll('[data-cite-chip]')

  it('asks for the comment at once, and keeps it on Enter', async () => {
    await render()
    await take()
    expect(chips()).toHaveLength(1)
    await write('why this?')
    await key({ key: 'Enter' })
    await wait()
    expect(field()).toBeNull()
    expect(files.map(citeOf)).toEqual([{ ...cite, comment: 'why this?' }])
    // The old record goes out of the store with the reason that deletes it.
    expect(reasons.at(-1)).toBe('remove')
    expect(chips()).toHaveLength(1)
    expect(chips()[0].textContent).toContain('why this?')
  })

  it('counts without a comment too', async () => {
    await render()
    await take()
    await key({ key: 'Enter' })
    await wait()
    expect(files.map(citeOf)).toEqual([cite])
    expect(field()).toBeNull()
  })

  it('asks before Escape throws a comment away, and Cancel takes the quote back', async () => {
    await render()
    await take()
    await write('half a')
    await key({ key: 'Escape' })
    expect(document.body.textContent).toContain('Discard your comment?')
    await act(async () => button('Keep editing')?.click())
    expect(field()?.value).toBe('half a')
    await key({ key: 'Escape' })
    await act(async () => button('Discard')?.click())
    await wait()
    expect(chips()).toHaveLength(0)
    expect(files).toEqual([])
    const editor = document.querySelector('[contenteditable="true"]')
    expect(editor?.textContent?.replace(/\u200b|\ufeff/g, '')).toBe('')
  })

  it('goes out with its comment on Cmd+Enter', async () => {
    await render()
    await take()
    await write('explain')
    await key({ key: 'Enter', metaKey: true })
    await wait()
    expect(onSubmit).toHaveBeenCalledOnce()
    const [{ attachments }] = onSubmit.mock.calls[0]
    expect(attachments.map(citeOf)).toEqual([{ ...cite, comment: 'explain' }])
  })

  it('gets another comment later', async () => {
    await render({
      initialText: 'why is  slow',
      initialAttachments: [
        { ...citeAttachment({ ...cite, comment: 'old' }, 'c'), offset: 7 },
      ],
    })
    expect(field()).toBeNull()
    await act(async () => button('Edit the comment')?.click())
    await wait()
    expect(field()?.value).toBe('old')
    await write('new')
    await key({ key: 'Enter' })
    await wait()
    expect(files.map((file) => citeOf(file)?.comment)).toEqual(['new'])
  })
})

describe('a sent message', () => {
  const show = async (attachments: Attachment[], content: string) => {
    const open = vi.fn()
    await act(async () =>
      root.render(
        <TooltipProvider>
          <CiteOpenContext.Provider value={open}>
            <Message
              message={
                {
                  id: 'e_5',
                  role: 'user',
                  content,
                  attachments,
                  createdAt: 1,
                } as ChatMessage
              }
            />
          </CiteOpenContext.Provider>
        </TooltipProvider>,
      ),
    )
    return open
  }

  it('shows the quote in its place, with the comment, and goes back', async () => {
    const quote = { ...cite, comment: 'why?' }
    const open = await show(
      [{ ...citeAttachment(quote, 'e_5-cite-1'), offset: 7 }],
      'Compare with that',
    )
    const card = document.querySelector('[data-cite-card]')
    expect(card?.textContent).toBe('…Use the cache first.…why?')
    const said = document.querySelector('.chat-user-bubble')?.textContent
    expect(said).toMatch(/^Compare\s*…Use the cache first\.…why\?\s*with that/)
    expect(document.querySelector('[data-user-attachments]')).toBeNull()
    await act(async () => button(/Quote from a reply/)?.click())
    expect(open).toHaveBeenCalledWith(quote)
  })

  it('keeps files above the words, and a written token as text', async () => {
    await show(
      [
        { id: 'f', name: 'a.txt', type: 'text/plain', size: 1 },
        { ...citeAttachment(cite, 'x-cite-1'), offset: 0 },
      ],
      '@cite(id="nobody") hi',
    )
    expect(document.querySelectorAll('[data-cite-card]')).toHaveLength(1)
    expect(
      document.querySelector('[data-user-attachments]')?.textContent,
    ).toContain('a.txt')
  })
})

describe('the way back', () => {
  let open: ((cite: Cite) => void) | null = null
  function Chat({ html }: { html: string }) {
    const rootRef = useRef<HTMLDivElement>(null)
    const messagesRef = useRef(messages)
    return (
      <ChatCites
        rootRef={rootRef}
        sessionId="s"
        messagesRef={messagesRef}
        canCite={false}
        drafted={() => []}
      >
        {/* biome-ignore lint/security/noDangerouslySetInnerHtml: a fixture */}
        <div ref={rootRef} dangerouslySetInnerHTML={{ __html: html }} />
        <CiteOpenContext.Consumer>
          {(value) => {
            open = value
            return null
          }}
        </CiteOpenContext.Consumer>
      </ChatCites>
    )
  }
  const go = async (html: string, quote: Cite, ms = 400) => {
    const list = `<div data-message-list>${html}</div>`
    await act(async () => root.render(<Chat html={list} />))
    await act(async () => open?.(quote))
    await wait(ms)
  }
  const said = () => document.querySelector('[role="status"]')?.textContent

  it('shows the words', async () => {
    await go(REPLY, { ...cite, text: 'cache first' })
    expect(said()).toBeUndefined()
    expect(document.activeElement?.getAttribute('data-message-row')).toBe(
      'e_1:0',
    )
  })

  it('says that another chat is gone', async () => {
    getSession.mockResolvedValue(null)
    await go(REPLY, {
      ...cite,
      text: 'nowhere',
      source: { ...cite.source, session_id: 'gone' } as Cite['source'],
    })
    expect(said()).toContain('no longer there')
  })
})
