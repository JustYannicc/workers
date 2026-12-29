// @vitest-environment jsdom

import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { registerExtSelectionAction } from '@/lib/ui-slots'
import type { SelectionActionProps } from '@/types/injectable-ui'
import { SelectionToolbar } from './ChatAside'

;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

const quote = { messageId: 'm1', text: 'views' }
const rect = new DOMRect(100, 300, 40, 20)
const bounds = new DOMRect(0, 100, 800, 600)

let root: Root
let container: HTMLElement
let picked: typeof quote | null
let reply: SelectionActionProps | undefined
let offs: (() => void)[] = []
const onAsk = vi.fn()

beforeEach(() => {
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => {
    cb(0)
    return 0
  })
  picked = quote
  reply = undefined
  onAsk.mockReset()
  container = document.createElement('div')
  container.innerHTML =
    '<div data-message-list><div data-message-row><p>text</p></div></div><nav><button>elsewhere</button></nav>'
  document.body.appendChild(container)
  root = createRoot(document.createElement('div'))
  act(() =>
    root.render(
      <SelectionToolbar
        read={() => (picked ? { quote: picked, rect, bounds, reply } : null)}
        onAsk={onAsk}
      />,
    ),
  )
})

afterEach(() => {
  act(() => root.unmount())
  for (const off of offs) off()
  offs = []
  container.remove()
  vi.unstubAllGlobals()
})

const toolbar = () => document.querySelector('[data-selection-toolbar]')
const fire = (target: EventTarget, type: string) =>
  act(() => {
    target.dispatchEvent(new Event(type, { bubbles: true }))
  })

describe('SelectionToolbar', () => {
  it('shows over a selection and asks about it', () => {
    fire(document, 'selectionchange')
    expect(toolbar()).not.toBeNull()
    const ask = [...document.querySelectorAll('button')].find(
      (b) => b.textContent === 'Ask in side chat',
    )
    act(() => ask?.click())
    expect(onAsk).toHaveBeenCalledWith(quote)
    expect(toolbar()).toBeNull()
  })

  it('hides on Escape and when the selection leaves the transcript box', () => {
    fire(document, 'selectionchange')
    act(() => {
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    })
    expect(toolbar()).toBeNull()
    picked = { ...quote, text: 'other' }
    fire(document, 'selectionchange')
    expect(toolbar()).not.toBeNull()
    picked = null
    fire(document, 'selectionchange')
    expect(toolbar()).toBeNull()
  })

  // What reaches the window unclaimed stops the running agent.
  const pressEscape = (init: KeyboardEventInit = {}) => {
    const event = new KeyboardEvent('keydown', {
      key: 'Escape',
      bubbles: true,
      cancelable: true,
      ...init,
    })
    act(() => {
      container.dispatchEvent(event)
    })
    return event
  }

  it('claims the Escape that hides it, and no other', () => {
    expect(pressEscape().defaultPrevented).toBe(false)
    fire(document, 'selectionchange')
    expect(pressEscape().defaultPrevented).toBe(true)
    expect(toolbar()).toBeNull()
    expect(pressEscape().defaultPrevented).toBe(false)
  })

  it('stays hidden while a streaming reply scrolls, so the next Escape is free', () => {
    fire(document, 'selectionchange')
    pressEscape()
    fire(window, 'scroll')
    fire(window, 'resize')
    fire(document, 'selectionchange')
    expect(toolbar()).toBeNull()
    expect(pressEscape().defaultPrevented).toBe(false)
    // Marking the same words again is a new wish.
    const text = container.querySelector('p') as HTMLElement
    fire(text, 'pointerdown')
    fire(text, 'pointerup')
    expect(toolbar()).not.toBeNull()
  })

  it('claims it before the window hears it, whoever listened first', () => {
    const heard: boolean[] = []
    const listener = (event: Event) => heard.push(event.defaultPrevented)
    window.addEventListener('keydown', listener)
    fire(document, 'selectionchange')
    pressEscape()
    pressEscape()
    window.removeEventListener('keydown', listener)
    expect(heard).toEqual([true, false])
  })

  it('leaves an Escape that something else answered, or an input method has', () => {
    fire(document, 'selectionchange')
    pressEscape({ isComposing: true })
    pressEscape({ keyCode: 229 })
    container.addEventListener('keydown', (event) => event.preventDefault(), {
      once: true,
    })
    pressEscape()
    expect(toolbar()).not.toBeNull()
  })

  it('waits for the press to end, and a press elsewhere does not bring it back', () => {
    const text = container.querySelector('p') as HTMLElement
    const elsewhere = container.querySelector('nav button') as HTMLElement
    fire(text, 'pointerdown')
    fire(document, 'selectionchange')
    expect(toolbar()).toBeNull()
    fire(text, 'pointerup')
    expect(toolbar()).not.toBeNull()
    fire(elsewhere, 'pointerdown')
    fire(elsewhere, 'pointerup')
    expect(toolbar()).toBeNull()
  })

  it('recovers from a press that ends in a drag', () => {
    const text = container.querySelector('p') as HTMLElement
    fire(text, 'pointerdown')
    fire(text, 'pointercancel')
    fire(document, 'selectionchange')
    expect(toolbar()).not.toBeNull()
  })

  it('copies Markdown for a marked reply, and the plain words of anything else', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined)
    const write = vi.fn().mockResolvedValue(undefined)
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { write, writeText },
    })
    const made = vi.fn()
    vi.stubGlobal(
      'ClipboardItem',
      class {
        constructor(data: Record<string, Blob>) {
          made(Object.keys(data))
        }
      },
    )
    const press = () =>
      act(async () =>
        [...document.querySelectorAll('button')]
          .find((b) => /^Cop/.test(b.textContent ?? ''))
          ?.click(),
      )
    const text = container.querySelector('p') as HTMLElement
    fire(document, 'selectionchange')
    await press()
    expect(writeText).toHaveBeenCalledWith('views')

    text.innerHTML = '<span data-markdown="">see <strong>views</strong></span>'
    document
      .getSelection()
      ?.selectAllChildren(text.firstElementChild as Element)
    await press()
    expect(write).toHaveBeenCalledTimes(1)
    expect(made).toHaveBeenCalledWith(['text/html', 'text/plain'])
    Reflect.deleteProperty(navigator, 'clipboard')
  })
})

describe("workers' entries in the SelectionToolbar", () => {
  const add = (id: string, path = 'voice/page.js', label = id) => {
    const run = vi.fn()
    let off = () => {}
    act(() => {
      off = registerExtSelectionAction({
        id,
        label,
        icon: <svg />,
        run,
        path,
        scope: path.split('/')[0],
      })
    })
    offs.push(off)
    return { run, off: () => act(off) }
  }
  const buttons = () => [
    ...document.querySelectorAll<HTMLButtonElement>(
      '[data-selection-toolbar] button',
    ),
  ]
  const names = () =>
    buttons().map((b) => b.getAttribute('aria-label') ?? b.textContent)
  const markReply = () => {
    reply = {
      sessionId: 's1',
      messageId: 'e1',
      textId: 'e1:0',
      text: 'The views stay.',
      element: () => null,
      range: document.createRange(),
    }
    fire(document, 'selectionchange')
  }

  it('stand after the own buttons by id, over text of one reply only', () => {
    add('w-b')
    add('w-a')
    fire(document, 'selectionchange')
    expect(names()).toEqual(['Copy', 'Ask in side chat'])
    markReply()
    expect(names()).toEqual(['Copy', 'Ask in side chat', 'w-a', 'w-b'])
  })

  it('run with the mark, close the bar and clear the selection', () => {
    const { run } = add('w-a')
    markReply()
    const text = container.querySelector('p') as HTMLElement
    window.getSelection()?.selectAllChildren(text)
    act(() => buttons()[2].click())
    expect(run).toHaveBeenCalledExactlyOnceWith(reply)
    expect(toolbar()).toBeNull()
    expect(window.getSelection()?.rangeCount).toBe(0)
  })

  it('come and go while the bar is open, and the focus stays', () => {
    markReply()
    const ask = buttons()[1]
    act(() => ask.focus())
    const b = add('w-b')
    expect(document.activeElement).toBe(ask)
    const entry = buttons()[2]
    act(() => entry.focus())
    const a = add('w-a')
    expect(names().slice(2)).toEqual(['w-a', 'w-b'])
    expect(document.activeElement).toBe(entry)
    // Again from the same script: replaced, in the same button.
    const again = add('w-b', 'voice/page.js', 'New name')
    expect(names().slice(2)).toEqual(['w-a', 'New name'])
    expect(document.activeElement).toBe(entry)
    act(() => entry.click())
    expect(again.run).toHaveBeenCalledOnce()
    expect(b.run).not.toHaveBeenCalled()

    markReply()
    const copy = buttons()[0]
    act(() => copy.focus())
    a.off()
    expect(names().slice(2)).toEqual(['New name'])
    expect(document.activeElement).toBe(copy)
  })

  it('of two scripts with the same id stand side by side', () => {
    const one = add('same', 'a/page.js', 'One')
    const two = add('same', 'b/page.js', 'Two')
    markReply()
    expect(names().slice(2)).toEqual(['One', 'Two'])
    one.off()
    expect(names().slice(2)).toEqual(['Two'])
    act(() => buttons()[2].click())
    expect(two.run).toHaveBeenCalledOnce()
    expect(one.run).not.toHaveBeenCalled()
  })

  it('keep the bar on a phone: many wrap, and it stays centred', () => {
    vi.stubGlobal('innerWidth', 360)
    for (const n of [1, 2, 3, 4, 5, 6]) add(`w-${n}`)
    markReply()
    const bar = toolbar() as HTMLElement
    expect(bar.style.left).toBe('180px')
    expect(bar.className).toContain('flex-wrap')
    expect(bar.className).toContain('max-w-[calc(100vw-1rem)]')
  })
})
