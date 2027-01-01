// @vitest-environment jsdom
import { act, use } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { emptyChats, readEmptyChat } from '@/lib/empty-chat'
import type { EmptyChatProps } from '@/types/injectable-ui'
import { EmptyChatPart } from './EmptyChatPart'
import { EmptyChatLookLoader } from './look-state'
import './own-looks'
import { Starters } from './Starters'

let host: HTMLElement
let root: Root
const pick = vi.fn()
const undo: (() => void)[] = []

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  localStorage.clear()
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  for (const back of undo.splice(0)) back()
  emptyChats.choose(emptyChats.standIn)
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  pick.mockReset()
})

const draw = (dormant = false) =>
  act(async () =>
    root.render(
      <>
        <EmptyChatPart place="above" own={<h1>What now?</h1>} />
        <textarea />
        <Starters dormant={dormant} onPick={pick} />
        <EmptyChatLookLoader key="loader" />
      </>,
    ),
  )
/** A look of a worker's, chosen by the person. */
async function offer(
  Look: (props: EmptyChatProps) => React.ReactNode,
  load = async () => ({ default: Look }),
) {
  const look = readEmptyChat(
    { id: 'calm', title: 'Calm', load },
    'mywork',
    'mywork/page.js',
  )
  undo.push(emptyChats.offer(look))
  await act(async () => emptyChats.choose('mywork/calm'))
}
const button = (label: string) =>
  [...host.querySelectorAll('button')].find(
    (one) => (one.ariaLabel ?? one.textContent) === label,
  )
const count = (words: string) =>
  (host.textContent ?? '').split(words).length - 1

it("is the console's own, with no area around it, until another is chosen", async () => {
  await draw()
  expect(count('What now?')).toBe(1)
  expect(count('See what iii can do')).toBe(1)
  expect(host.querySelector('[data-empty-chat]')).toBeNull()
})

it('"Only the question" leaves the suggestions out', async () => {
  await draw()
  await act(async () => emptyChats.choose('ade:question'))
  expect(count('What now?')).toBe(1)
  expect(count('See what iii can do')).toBe(0)
})

it('a look arranges the rows, and gets nothing that does something', async () => {
  const seen: EmptyChatProps[] = []
  await offer((props) => {
    seen.push(props)
    const { place, rows, Question, Row } = props
    return place === 'above' ? (
      <Question />
    ) : (
      [...rows].reverse().map(({ id, title }) => (
        <Row key={id} id={id} className="mine">
          → {title}
        </Row>
      ))
    )
  })
  await draw()
  expect(count('What now?')).toBe(1)
  const below = host.querySelector('[data-empty-chat=below]')
  expect(
    [...(below?.querySelectorAll('.mine') ?? [])].map((b) => b.textContent),
  ).toEqual([
    '→ Build a feature',
    '→ Review my changes',
    '→ Explain this project',
  ])
  // Only the person presses one: `e2e/empty-chat.spec.ts`.
  await act(async () => below?.querySelector<HTMLElement>('.mine')?.click())
  expect(pick).not.toHaveBeenCalled()
  const { rows, ...others } = seen.at(-1) as EmptyChatProps
  expect(Object.keys(others).sort()).toEqual([
    'Question',
    'Row',
    'Rows',
    'narrow',
    'place',
  ])
  expect(Object.keys(rows[0]).sort()).toEqual(['group', 'id', 'title'])
})

it('puts the question there when a look leaves it out, and only once', async () => {
  await offer(() => <p>Hello</p>)
  await draw()
  expect(count('Hello')).toBe(2)
  expect(count('What now?')).toBe(1)
  await act(async () => emptyChats.choose(emptyChats.standIn))
  undo.splice(0).forEach((back) => {
    back()
  })
  await offer(({ Question }) => (
    <>
      <Question />
      <Question />
    </>
  ))
  expect(count('What now?')).toBe(1)
})

it('steps back without going while something is typed', async () => {
  await offer(({ Rows }) => <Rows />)
  await draw(true)
  const below = host.querySelector<HTMLElement>('[data-empty-chat=below]')
  expect(below?.hasAttribute('inert')).toBe(true)
  expect(below?.textContent).toContain('See what iii can do')
})

it('a look that breaks in one place gives way in both, and is tried again', async () => {
  vi.spyOn(console, 'error').mockImplementation(() => undefined)
  let broken = true
  await offer(({ place, Question }) => {
    if (place === 'below' && broken) throw new Error('no')
    return place === 'above' ? (
      <>
        <b>Calm here</b>
        <Question />
      </>
    ) : null
  })
  await draw()
  expect(count('Calm here')).toBe(0)
  expect(count('What now?')).toBe(1)
  expect(count('See what iii can do')).toBe(1)
  // On screen, and for a screen reader.
  expect(count('Calm stopped working.')).toBe(2)
  broken = false
  await act(async () => button('Try again')?.click())
  expect(count('Calm here')).toBe(1)
  expect(count('See what iii can do')).toBe(0)
  expect(count('stopped working')).toBe(0)
})

it('says so when a look can not be loaded, and "Keep this one" ends it', async () => {
  vi.spyOn(console, 'error').mockImplementation(() => undefined)
  await offer(
    () => null,
    async () => {
      throw new Error('gone')
    },
  )
  await draw()
  expect(count("Calm couldn't be loaded.")).toBe(2)
  expect(count('What now?')).toBe(1)
  await act(async () => button('Keep this one')?.click())
  expect(emptyChats.view().choice).toBe(emptyChats.standIn)
  expect(count("couldn't be loaded")).toBe(0)
})

it('keeps the place quiet for a moment when the worker is not there', async () => {
  vi.useFakeTimers()
  undo.push(() => vi.useRealTimers())
  await offer(() => <p>Hello</p>)
  // Its worker leaves.
  undo.pop()?.()
  await draw()
  expect(count("isn't running")).toBe(0)
  expect(host.querySelectorAll('[aria-busy=true]')).toHaveLength(2)
  await act(async () => vi.advanceTimersByTimeAsync(2_000))
  expect(count("mywork/calm isn't running.")).toBe(2)
  expect(host.querySelector('[aria-busy=true]')).toBeNull()
  expect(count('What now?')).toBe(1)
})

it('suggestions put away stay away in every look', async () => {
  localStorage.setItem('iii.composer.starters.hidden', '1')
  await offer(({ rows }) => <i>{rows.length} rows</i>)
  await draw()
  expect(count('0 rows')).toBe(2)
})

it('suggestions put away on the spot do not come back with another look', async () => {
  await draw()
  await act(async () => button('Hide suggestions')?.click())
  await offer(({ rows }) => <i>{rows.length} rows</i>)
  expect(count('0 rows')).toBe(2)
})

it('loads a look once for both places, and a new chat has it at once', async () => {
  const Look = ({ Question }: EmptyChatProps) => <Question />
  const load = vi.fn(async () => ({ default: Look }))
  await offer(Look, load)
  await draw()
  expect(load).toHaveBeenCalledOnce()
  const busy: number[] = []
  const watch = new MutationObserver(() =>
    busy.push(host.querySelectorAll('[aria-busy=true]').length),
  )
  watch.observe(host, { childList: true, subtree: true })
  // Another chat: its place is new, and the loader stays, as in `App`.
  await act(async () =>
    root.render(
      <>
        <section>
          <EmptyChatPart place="above" own={<h1>What now?</h1>} />
        </section>
        <EmptyChatLookLoader key="loader" />
      </>,
    ),
  )
  watch.disconnect()
  expect(host.querySelector('[data-empty-chat=above]')).not.toBeNull()
  expect(Math.max(0, ...busy)).toBe(0)
})

it('a look that waits for something itself gives way after its time', async () => {
  vi.useFakeTimers()
  undo.push(() => vi.useRealTimers())
  const never = new Promise<string>(() => {})
  await offer(() => <p>{use(never)}</p>)
  await draw()
  // The question is there meanwhile.
  expect(count('What now?')).toBe(1)
  await act(async () => vi.advanceTimersByTimeAsync(2_000))
  expect(count('What now?')).toBe(1)
  expect(count('See what iii can do')).toBe(1)
  expect(count('Calm stopped working.')).toBe(2)
})

it('goes with its worker and is back with it, and the typed words stay', async () => {
  vi.useFakeTimers()
  undo.push(() => vi.useRealTimers())
  const Look = ({ Question }: EmptyChatProps) => (
    <>
      <b>Calm here</b>
      <Question />
    </>
  )
  await draw()
  const box = host.querySelector('textarea') as HTMLTextAreaElement
  box.value = 'half a sent'
  await offer(Look)
  expect(count('Calm here')).toBe(2)
  await act(async () => undo.pop()?.())
  await act(async () => vi.advanceTimersByTimeAsync(2_000))
  expect(count('Calm here')).toBe(0)
  expect(count("isn't running")).toBe(2)
  await offer(Look)
  expect(count('Calm here')).toBe(2)
  expect(host.querySelector('textarea')).toBe(box)
  expect(box.value).toBe('half a sent')
})
