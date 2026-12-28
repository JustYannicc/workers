// @vitest-environment jsdom
import { act, useRef } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { useSentByHand } from './use-sent-by-hand'

const told = vi.fn()
let hook: ReturnType<typeof useSentByHand>
function Box({ empty }: { empty: boolean }) {
  const ref = useRef<HTMLDivElement>(null)
  hook = useSentByHand(ref, empty, told)
  return <div ref={ref} />
}

let root: Root
let host: HTMLElement
const show = (empty: boolean) =>
  act(async () => root.render(<Box empty={empty} />))
const write = () =>
  host.firstElementChild?.dispatchEvent(
    new InputEvent('beforeinput', { inputType: 'insertText', bubbles: true }),
  )
const sendByHand = () => hook.hand(() => hook.sent('Sum up', false))

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  told.mockClear()
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
  await show(true)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  vi.unstubAllGlobals()
})

it('tells what was typed and sent by hand, once', async () => {
  write()
  await show(false)
  sendByHand()
  expect(told.mock.calls).toEqual([
    [{ text: 'Sum up', typed: true, withFiles: false }],
  ])
})

it('tells nothing of what the page sent', () => {
  write()
  hook.sent('Sum up', false)
  hook.hand(() => {})
  hook.sent('Sum up', false)
  expect(told).not.toHaveBeenCalled()
})

// Prevents: a page's words taken for the person's, because of a stray space or
// of a text that is gone again.
it.each([
  [
    'the text was taken out again',
    async () => {
      await show(false)
      await show(true)
    },
  ],
  ['only blanks are left', async () => hook.placed()],
])('forgets what was typed once %s', async (_, clear) => {
  write()
  await clear()
  sendByHand()
  expect(told.mock.lastCall?.[0]).toMatchObject({ typed: false })
})
