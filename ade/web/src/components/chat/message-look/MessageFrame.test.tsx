// @vitest-environment jsdom
import { act, type ComponentType, useLayoutEffect, useRef } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { BUBBLE_LOOK, messageLooks, readMessageLook } from '@/lib/message-looks'
import '@/lib/parts/kinds'
import { useExtensionScope } from '@/lib/ui-scope'
import type { AssistantMessage, Message as Said } from '@/types/chat'
import type { MessageLookProps } from '@/types/injectable-ui'
import { Message } from '../Message'
import { MessageLookPlace } from './MessageFrame'

;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

const mine: Said = {
  id: 'mine',
  role: 'user',
  content: 'What does it cost?',
  createdAt: 1,
}
const answer: AssistantMessage = {
  id: 'answer',
  role: 'assistant',
  content: 'Three coins.',
  agent: 'Ada',
  createdAt: 2,
}

let host: HTMLElement
let root: Root
const offs: (() => void)[] = []

beforeEach(() => {
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
})
afterEach(() => {
  act(() => root.unmount())
  host.remove()
  act(() => messageLooks.choose(BUBBLE_LOOK))
  for (const off of offs.splice(0)) off()
  localStorage.clear()
  vi.restoreAllMocks()
})

function List({ sent = false, said }: { sent?: boolean; said: Said[] }) {
  const list = useRef<HTMLDivElement>(null)
  return (
    <TooltipProvider>
      <div ref={list}>
        <MessageLookPlace list={list} sent={sent}>
          {said.map((message) => (
            <Message key={message.id} message={message} />
          ))}
        </MessageLookPlace>
      </div>
    </TooltipProvider>
  )
}
const draw = (said: Said[] = [mine, answer], sent = false) =>
  act(async () => root.render(<List said={said} sent={sent} />))
/** A look of the test's own, chosen. */
const wear = (Component: ComponentType<MessageLookProps>) =>
  act(async () => {
    offs.push(
      messageLooks.offer({
        key: 'ade:tried',
        title: 'Tried',
        author: 'beside',
        Component,
      }),
    )
    messageLooks.choose('ade:tried')
  })
const all = (selector: string) => [...host.querySelectorAll(selector)]
const authors = () =>
  all('.message-frame-author').map((author) => author.textContent)
const times = (words: string) =>
  (host.textContent ?? '').split(words).length - 1

describe('the look of a message', () => {
  it("is the console's own bubble until another is chosen", async () => {
    await draw()
    expect(all('.chat-user-bubble')).toHaveLength(1)
    expect(all('.message-frame')).toHaveLength(0)
    for (const key of ['ade:letter', 'ade:close']) {
      await act(async () => messageLooks.choose(key))
      expect(all('.chat-user-bubble')).toHaveLength(0)
      expect(all('.message-frame-look')).toHaveLength(2)
      expect(times('What does it cost?')).toBe(1)
      expect(times('Three coins.')).toBe(1)
      expect(all('[aria-label="copy message"]')).toHaveLength(1)
      expect(all('[aria-label="Copy reply"]')).toHaveLength(1)
    }
  })

  it('is handed who, when, how far and three pieces', async () => {
    const got: object[] = []
    await wear((props) => {
      got.push(props)
      return null
    })
    await draw()
    expect(got.map((props) => Object.keys(props).sort())[0]).toEqual(
      [
        'Body',
        'Files',
        'Foot',
        'at',
        'continues',
        'from',
        'narrow',
        'working',
      ].sort(),
    )
    expect(JSON.stringify(got)).not.toMatch(/cost|coins|mine|answer|Ada/)
  })
})

describe('what the console draws around a look', () => {
  it('has the words there from the first layout, also after another look', async () => {
    const seen: number[] = []
    const Watches = ({ Body }: MessageLookProps) => {
      useLayoutEffect(() => {
        seen.push(times('Three coins.'))
      }, [])
      return <Body />
    }
    await act(async () => messageLooks.choose('ade:letter'))
    await draw([answer])
    expect(times('Three coins.')).toBe(1)
    await wear(Watches)
    // Before that the list would have shrunk, and lost its place.
    expect(seen).toEqual([1])
    expect(times('Three coins.')).toBe(1)
  })

  it('puts below what it leaves out', async () => {
    await wear(() => <p>Nothing else</p>)
    await draw()
    expect(times('What does it cost?')).toBe(1)
    expect(times('Three coins.')).toBe(1)
    for (const look of all('.message-frame-look'))
      expect(look.textContent).toBe('Nothing else')
    expect(all('[aria-label="Copy reply"]')).toHaveLength(1)
  })

  it('draws once what it places twice', async () => {
    await wear(({ Body }) => (
      <>
        <Body />
        <Body />
      </>
    ))
    await draw()
    expect(times('Three coins.')).toBe(1)
  })

  it('says who wrote each message outside its box', async () => {
    await wear(({ from }) => <p>{from === 'agent' ? 'You' : 'Ada'}</p>)
    await draw()
    expect(authors()).toEqual(['You', 'Ada'])
    for (const author of all('.message-frame-author'))
      expect(author.closest('.message-frame-look')).toBeNull()
    expect(
      all('.message-frame-author').map((el) => el.getAttribute('data-kind')),
    ).toEqual(['person', 'agent'])
  })

  it("doesn't call a message the person's where no person started the chat", async () => {
    await wear(({ Body }) => <Body />)
    await draw([mine], true)
    expect(authors()).toEqual(['Sent to this chat'])
  })

  it('keeps the button of a held picture outside its box', async () => {
    const picture = {
      ...answer,
      content: 'See ![chart](https://pictures.example/chart.png) here',
    }
    const button = () => host.querySelector('[aria-label^="Show picture"]')
    await draw([picture])
    expect(button()).not.toBeNull()
    await wear(({ Body }) => <Body />)
    expect(button()?.closest('.message-frame-held')).not.toBeNull()
    expect(button()?.closest('.message-frame-look')).toBeNull()
    expect(button()?.textContent).toContain('pictures.example')
    expect(host.querySelector('img')).toBeNull()
  })
})

describe('a look that fails', () => {
  it("gives the whole chat back to the console's own", async () => {
    vi.spyOn(console, 'error').mockImplementation(() => undefined)
    await wear(({ from, Body }) => {
      if (from === 'agent') throw new Error('broken')
      return <Body />
    })
    await draw()
    expect(all('.message-frame')).toHaveLength(0)
    expect(all('.chat-user-bubble')).toHaveLength(1)
    expect(times('Three coins.')).toBe(1)
  })
})

describe("a worker's look", () => {
  let codes = 0
  /** Each offer is new code, as after a change in the worker. */
  const fromWorker = (
    load: () => Promise<{ default: ComponentType<MessageLookProps> }>,
    more: object = {},
  ) =>
    act(async () => {
      const revision = String(++codes)
      offs.push(
        messageLooks.offer(
          readMessageLook(
            { id: 'letters', title: 'Letters', load, ...more },
            'worker',
            'worker/page.js',
            () => revision,
          ),
        ),
      )
      messageLooks.choose('worker/letters')
    })
  const why = () => host.querySelector('.message-frame-why')?.textContent
  const press = (words: string) =>
    act(async () =>
      [...host.querySelectorAll('button')]
        .find((button) => button.textContent === words)
        ?.click(),
    )

  it('loads once it is chosen, and its styles count in its box alone', async () => {
    const load = vi.fn(async () => ({
      default: ({ Body }: MessageLookProps) => <Body />,
    }))
    offs.push(
      messageLooks.offer(
        readMessageLook(
          { id: 'other', title: 'Other', load },
          'worker',
          'worker/page.js',
        ),
      ),
    )
    await draw()
    expect(load).not.toHaveBeenCalled()
    await fromWorker(load, { author: 'beside' })
    expect(load).toHaveBeenCalledOnce()
    expect(all('.message-frame')).toHaveLength(2)
    expect(all('.message-frame-look > [data-iii-ui="worker"]')).toHaveLength(2)
    for (const author of all('.message-frame-author'))
      expect(author.closest('[data-iii-ui]')).toBeNull()
    expect(why()).toBe('')
  })

  it('is refused with a place for the author that is none', () => {
    expect(() =>
      readMessageLook(
        {
          id: 'mine',
          title: 'Mine',
          author: 'nowhere' as 'above',
          load: async () => ({ default: () => null }),
        },
        'worker',
        'worker/page.js',
      ),
    ).toThrow('author is one of')
  })

  it("gives way to the console's own when it can't be loaded, and says so", async () => {
    vi.spyOn(console, 'error').mockImplementation(() => undefined)
    await draw()
    let there = false
    await fromWorker(async () => {
      if (!there) throw new Error('gone')
      return { default: ({ Body }) => <Body /> }
    })
    expect(all('.chat-user-bubble')).toHaveLength(1)
    expect(why()).toContain("Letters couldn't be loaded.")
    there = true
    await press('Try again')
    expect(all('.message-frame')).toHaveLength(2)
    expect(why()).toBe('')
  })

  it("never draws one worker's look under the name of the next one", async () => {
    vi.spyOn(console, 'error').mockImplementation(() => undefined)
    await draw()
    await fromWorker(async () => ({
      default: ({ Body }) => (
        <>
          First <Body />
        </>
      ),
    }))
    expect(times('First')).toBe(2)
    let come = (_: { default: ComponentType<MessageLookProps> }) => {}
    const load = () =>
      new Promise<{ default: ComponentType<MessageLookProps> }>((done) => {
        come = done
      })
    await act(async () => {
      offs.push(
        messageLooks.offer(
          readMessageLook(
            { id: 'second', title: 'Second', load },
            'other',
            'other/page.js',
          ),
        ),
      )
      messageLooks.choose('other/second')
    })
    // Its code isn't there yet: the console's own, not the first one's.
    expect(times('First')).toBe(0)
    expect(all('.message-frame')).toHaveLength(0)
    await act(async () => come({ default: ({ Body }) => <Body /> }))
    expect(all('.message-frame-look > [data-iii-ui="other"]')).toHaveLength(2)
    expect(times('First')).toBe(0)
    expect(why()).toBe('')
  })

  it('gives way in the whole chat when it throws, until the person tries it again', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => undefined)
    let bad = true
    await draw()
    await fromWorker(async () => ({
      default: ({ from, Body }) => {
        if (bad && from === 'agent') throw new Error('broken')
        return <Body />
      },
    }))
    expect(all('.message-frame')).toHaveLength(0)
    expect(why()).toContain('Letters stopped working.')
    bad = false
    await press('Try again')
    expect(all('.message-frame')).toHaveLength(2)
  })

  it("keeps the pieces in the console's styles", async () => {
    const picture = { ...answer, memory: undefined }
    await draw([picture])
    let around: string | undefined
    await fromWorker(async () => ({
      default: ({ Foot }) => {
        around = useExtensionScope()
        return <Foot />
      },
    }))
    expect(around).toBe('worker')
    const more = host.querySelector<HTMLElement>(
      '[aria-label="More reply actions"]',
    )
    await act(async () => more?.click())
    const menu = document.querySelector('[role="menu"]')
    expect(menu).not.toBeNull()
    expect(menu?.closest('[data-iii-ui]')).toBeNull()
  })

  it('gives way when it keeps the words out of sight', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
    try {
      let height = 40
      vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(
        function (this: Element) {
          const own = this.matches('[data-folds]') ? height : 40
          const at = { top: 0, left: 0, right: 300, bottom: own }
          return { ...at, width: 300, height: own } as DOMRect
        },
      )
      await draw()
      const load = async () => ({
        default: ({ Body }: MessageLookProps) => (
          // Both by name: jsdom doesn't split the short form.
          <div
            data-folds=""
            style={{ overflowX: 'hidden', overflowY: 'hidden' }}
          >
            <Body />
          </div>
        ),
      })
      await fromWorker(load)
      const wait = () => act(async () => vi.advanceTimersByTime(1_500))
      await wait()
      expect(all('.message-frame')).toHaveLength(2)
      height = 0
      await fromWorker(load)
      expect(all('.message-frame')).toHaveLength(2)
      await wait()
      expect(all('.message-frame')).toHaveLength(0)
      expect(times('Three coins.')).toBe(1)
      expect(why()).toContain('Letters stopped working.')
    } finally {
      vi.useRealTimers()
    }
  })

  it("is the console's own again while the worker is away", async () => {
    await draw()
    await fromWorker(async () => ({ default: ({ Body }) => <Body /> }))
    expect(all('.message-frame')).toHaveLength(2)
    await act(async () => offs.pop()?.())
    expect(all('.chat-user-bubble')).toHaveLength(1)
    expect(why()).toContain("worker/letters isn't running.")
    await press('Keep these')
    expect(why()).toBe('')
    expect(messageLooks.view().wanted).toBe(BUBBLE_LOOK)
  })
})
