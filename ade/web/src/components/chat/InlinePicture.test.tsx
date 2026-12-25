// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Markdown } from '@/lib/markdown'

let list: HTMLElement
let root: Root

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  list = document.body.appendChild(document.createElement('section'))
  list.dataset.messageList = ''
  list.dataset.tailScroll = 'following'
  root = createRoot(list)
})
afterEach(async () => {
  await act(() => root.unmount())
  list.remove()
  vi.unstubAllGlobals()
})

const draw = (src: string, key = 'a') =>
  act(() =>
    root.render(<Markdown key={key}>{`![shot](${src})\n\nBelow.`}</Markdown>),
  )
const picture = () =>
  list.querySelector<HTMLImageElement>('img.chat-prose-image')
/** jsdom loads nothing and lays nothing out. */
const load = (width: number, height: number, bottom = 300) => {
  const img = picture() as HTMLImageElement
  Object.defineProperties(img, {
    naturalWidth: { value: width },
    naturalHeight: { value: height },
  })
  list.getBoundingClientRect = () => new DOMRect(0, 0, 800, 600)
  img.getBoundingClientRect = () => new DOMRect(0, bottom - 270, 480, 270)
  return act(() => img.dispatchEvent(new Event('load')))
}

describe('the room of a picture in a reply', () => {
  it('is kept while it loads, and becomes its own size', async () => {
    await draw('/shots/new.png')
    expect(picture()?.dataset.room).toBe('kept')
    await load(1200, 400)
    expect(picture()?.dataset.room).toBeUndefined()
    expect(picture()?.getAttribute('width')).toBe('1200')
    expect(picture()?.getAttribute('height')).toBe('400')
  })

  it('is exactly its size when it was drawn before', async () => {
    await draw('/shots/seen.png')
    await load(1200, 400)
    await draw('/shots/seen.png', 'drawn again')
    expect(picture()?.dataset.room).toBeUndefined()
    expect(picture()?.getAttribute('height')).toBe('400')
  })

  it('stays as it is for somebody reading the text below', async () => {
    list.dataset.tailScroll = 'paused'
    await draw('/shots/read.png')
    let seen: (entries: { isIntersecting: boolean }[]) => void = () => {}
    const disconnect = vi.fn()
    vi.stubGlobal(
      'IntersectionObserver',
      class {
        constructor(callback: typeof seen) {
          seen = callback
        }
        observe() {}
        disconnect = disconnect
      },
    )
    await load(400, 1200)
    expect(picture()?.dataset.room).toBe('kept')
    // No grey field around one that is smaller than its room.
    expect(picture()?.dataset.arrived).toBe('')
    await act(() => seen([{ isIntersecting: true }]))
    expect(picture()?.dataset.room).toBe('kept')
    // Out of view it can change, also in a row that stays drawn.
    await act(() => seen([{ isIntersecting: false }]))
    expect(picture()?.dataset.room).toBeUndefined()
    expect(picture()?.getAttribute('height')).toBe('1200')
    expect(disconnect).toHaveBeenCalled()
  })

  it.each(['transcriptOpening', 'transcriptArriving'])(
    'changes at once while nobody reads yet (%s)',
    async (mark) => {
      list.dataset.tailScroll = 'paused'
      list.dataset[mark] = ''
      await draw(`/shots/${mark}.png`)
      await load(400, 1200)
      expect(picture()?.dataset.room).toBeUndefined()
      delete list.dataset[mark]
    },
  )

  it('changes at once above or below the part in view', async () => {
    list.dataset.tailScroll = 'paused'
    await draw('/shots/above.png')
    await load(400, 1200, -10)
    expect(picture()?.dataset.room).toBeUndefined()
    await draw('/shots/below.png')
    await load(400, 1200, 900)
    expect(picture()?.dataset.room).toBeUndefined()
  })

  it('is given back when the picture is broken', async () => {
    await draw('/shots/gone.png')
    await act(() => picture()?.dispatchEvent(new Event('error')))
    expect(picture()).toBeNull()
    expect(list.querySelector('[data-image-chip]')).not.toBeNull()
  })

  it('starts over for another address', async () => {
    await draw('/shots/one.png')
    await load(1200, 400)
    await draw('/shots/two.png')
    expect(picture()?.dataset.room).toBe('kept')
  })
})
