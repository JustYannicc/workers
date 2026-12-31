// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { setConnectionGone } from '@/lib/engine-return'
import {
  changeWaitingSend,
  removeWaitingSend,
  resetWaitingSendsForTests,
  waitForConnection,
  waitingSends,
} from '@/lib/waiting-sends'
import { useWaitingRows } from './use-waiting-rows'

const edits = {
  edit: vi.fn(),
  reserve: vi.fn(async () => true),
  release: vi.fn(),
  abandon: vi.fn(),
}
const settled = vi.fn()
let view: ReturnType<typeof useWaitingRows>
let root: Root
function View() {
  view = useWaitingRows('s', edits, settled)
  return null
}
const plums = { text: 'two plums', attachments: [] }

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.clearAllMocks()
  setConnectionGone(true)
  waitForConnection({
    id: 'plums',
    conversationId: 's',
    place: 1,
    text: 'plums',
    attachments: [],
    seen: null,
    known: [],
    newChat: false,
    send: async () => 'sent',
  })
  root = createRoot(document.createElement('div'))
  await act(async () => root.render(<View />))
})
afterEach(async () => {
  await act(async () => root.unmount())
  resetWaitingSendsForTests()
  setConnectionGone(false)
  vi.unstubAllGlobals()
})

it('leaves the harness its own messages', () => {
  view.edit('other', plums)
  view.release('other')
  view.abandon('other', plums, true, false)
  expect(edits.edit).toHaveBeenCalledWith('other', plums)
  expect(edits.release).toHaveBeenCalledWith('other')
  expect(edits.abandon).toHaveBeenCalledWith('other', plums, true, false)
})

it('an edit that is left stands there and asks', async () => {
  await act(() => view.reserve('plums'))
  await act(async () => view.abandon('plums', plums))
  expect(waitingSends('s')[0]).toMatchObject({
    text: 'two plums',
    stays: 'edited',
  })
  expect(edits.abandon).not.toHaveBeenCalled()
})

it.each(['edit', 'abandon'] as const)(
  'words of an %s are kept when another view sent or removed the message',
  async (how) => {
    await act(() => view.reserve('plums'))
    await act(async () => {
      removeWaitingSend('s', 'plums')
    })
    await act(async () => view[how]('plums', plums))
    expect(edits.abandon).toHaveBeenCalledExactlyOnceWith(
      'plums',
      plums,
      true,
      true,
    )
  },
)

it('one that is closed unchanged takes nothing back that another view changed', async () => {
  await act(() => view.reserve('plums'))
  await act(async () => {
    changeWaitingSend('s', 'plums', { text: 'three plums', attachments: [] })
  })
  await act(async () =>
    view.abandon('plums', { text: 'plums', attachments: [] }),
  )
  expect(waitingSends('s')[0].text).toBe('three plums')
})

// Prevents: words that were taken out or sent back after a reload, from what was kept of
// their edit.
it.each(['edit', 'remove', 'release', 'abandon'] as const)(
  'what a reload would bring back of an edit goes with its end: %s',
  async (how) => {
    await act(() => view.reserve('plums'))
    expect(settled).not.toHaveBeenCalled()
    await act(async () => {
      if (how === 'edit') view.edit('plums', plums)
      else if (how === 'remove') view.edit('plums', null)
      else if (how === 'release') view.release('plums')
      else view.abandon('plums', plums)
    })
    expect(settled).toHaveBeenCalledExactlyOnceWith('plums')
    view.edit('other', plums)
    expect(settled).toHaveBeenCalledOnce()
  },
)
