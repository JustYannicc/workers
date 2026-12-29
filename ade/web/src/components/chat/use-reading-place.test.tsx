// @vitest-environment jsdom
import { act, useRef } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { saveOpenAtYourMessage } from '@/lib/open-at-your-message'
import type { Message } from '@/types/chat'
import { readReadingPlace } from './reading-place'
import type { TailScrollState } from './tail-scroll'
import { type FlatTimelineRow, rowIndexByEntryId } from './transcript-window'
import { useReadingPlace, useRememberedRow } from './use-reading-place'

const rows: FlatTimelineRow[] = [
  {
    kind: 'message',
    key: 'q1',
    message: { id: 'q1', role: 'user', content: 'Q', createdAt: 1 } as Message,
    staggerIndex: 0,
  },
]
const follow = vi.fn()
let hook: ReturnType<typeof useReadingPlace>

/** The list around the hook: the question stands `below` the top of the view,
 *  and there is nothing left to scroll. */
function List({ below }: { below: number }) {
  const container = useRef<HTMLElement>(null)
  const content = useRef<HTMLDivElement>(null)
  const place = (node: HTMLElement | null, top: number) => {
    if (!node) return
    node.getBoundingClientRect = () =>
      ({ top, bottom: top + 40, height: 40 }) as DOMRect
    Object.defineProperties(node, {
      clientHeight: { value: 300, configurable: true },
      scrollHeight: { value: 300, configurable: true },
    })
  }
  hook = useReadingPlace({
    remembered: useRememberedRow('c', false, rows, rowIndexByEntryId(rows)),
    containerRef: container,
    contentRef: content,
    tailStateRef: useRef<TailScrollState>('paused'),
    openingRef: useRef(false),
    moveTo: () => {},
    follow,
  })
  return (
    <section
      ref={(node) => {
        container.current = node
        place(node, 0)
      }}
    >
      <div ref={content}>
        <div
          ref={(node) => place(node, below)}
          data-message-row="q1"
          data-index="0"
        />
        <img alt="on its way" />
      </div>
    </section>
  )
}

let root: Root
const open = (below: number, pictureComes: boolean) => {
  vi.spyOn(HTMLImageElement.prototype, 'complete', 'get').mockReturnValue(
    !pictureComes,
  )
  act(() => root.render(<List below={below} />))
  act(() => {
    expect(hook.start()).toBe(true)
    hook.release()
  })
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  sessionStorage.clear()
  saveOpenAtYourMessage(true)
  follow.mockClear()
  root = createRoot(document.body.appendChild(document.createElement('div')))
})
afterEach(() => {
  act(() => root.unmount())
  document.body.replaceChildren()
  saveOpenAtYourMessage(false)
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('a chat that opened at the last message of the person', () => {
  it('follows its end when that is in view, and is no place they left', () => {
    open(16, false)
    expect(follow).toHaveBeenCalledOnce()
    act(() => root.render(null))
    expect(readReadingPlace('c')).toBeNull()
  })

  it('is theirs once they move, also while a picture is on its way', () => {
    // Too far down to get there before the picture has its size.
    open(200, true)
    expect(follow).not.toHaveBeenCalled()
    act(() => hook.moved())
    expect(follow).not.toHaveBeenCalled()
    act(() => root.render(null))
    expect(readReadingPlace('c')?.entry).toBe('q1')
  })
})
