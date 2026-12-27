// @vitest-environment jsdom

import type { FileDiffOptions, SelectedLineRange } from '@pierre/diffs'
import type { MultiFileDiffProps } from '@pierre/diffs/react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { FileDiff, type FileDiffProps } from './FileDiff'

const seen = vi.hoisted(() => ({
  props: undefined as unknown,
}))

// The renderer draws in a shadow root and measures; what it is given is enough.
vi.mock('@pierre/diffs/react', () => ({
  EditProvider: ({ children }: { children?: React.ReactNode }) => children,
  MultiFileDiff: (props: MultiFileDiffProps<undefined>) => {
    seen.props = props
    return (
      <div data-diff="">
        {props.lineAnnotations?.map((on, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: as the renderer does
          <div key={index} data-under={`${on.side}-${on.lineNumber}`}>
            {props.renderAnnotation?.(on)}
          </div>
        ))}
      </div>
    )
  },
}))
vi.mock('@/hooks/use-theme', () => ({ useTheme: () => ['dark', vi.fn()] }))

const OLD = 'one\ntwo\nthree\n'
const NEW = 'one\nTWO\nthree\n'
const onAdd = vi.fn()
let commenting = { draftKey: '', onAdd }
let count = 0
let root: Root

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  onAdd.mockReset().mockReturnValue(true)
  // Drafts outlive a test as they outlive a diff.
  commenting = { draftKey: `test ${count++}`, onAdd }
  root = createRoot(document.body.appendChild(document.createElement('div')))
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.replaceChildren()
  vi.unstubAllGlobals()
})

const show = ({
  before = OLD,
  after = NEW,
  ...props
}: Partial<FileDiffProps> & {
  before?: string
  after?: string
} = {}) =>
  act(async () =>
    root.render(
      <FileDiff
        oldFile={{ name: 'a.ts', contents: before }}
        newFile={{ name: 'a.ts', contents: after }}
        commenting={commenting}
        {...props}
      />,
    ),
  )
const drawn = () => seen.props as MultiFileDiffProps<undefined>
const options = () => drawn().options as FileDiffOptions<undefined>
/** The caret goes to the form once it is in its place. */
const placed = () =>
  act(async () => {
    await new Promise((resolve) => requestAnimationFrame(resolve))
  })
/** Drags the plus over the lines, by way of `via`. */
const choose = async (
  range: SelectedLineRange,
  ...via: SelectedLineRange[]
) => {
  await act(async () => {
    options().onLineSelectionStart?.({ ...range, end: range.start })
    for (const step of [...via, range]) options().onLineSelectionChange?.(step)
    options().onGutterUtilityClick?.(range)
  })
  await placed()
}
const field = () => document.querySelector('textarea')
const number = (label: string) =>
  [...document.querySelectorAll('label')]
    .find((one) => one.textContent === label)
    ?.querySelector('input')
const chosen = () => [number('From line')?.value, number('to line')?.value]
const old = () =>
  document.querySelector<HTMLInputElement>('input[type="checkbox"]')
const under = () =>
  field()?.closest('[data-under]')?.getAttribute('data-under')
const said = () => document.querySelector('[role="status"]')?.textContent
const button = (name: string) => {
  const found = [...document.querySelectorAll('button')].find(
    (one) => one.textContent?.trim() === name,
  )
  if (!found) throw new Error(`No button ${name}`)
  return found
}
const press = (name: string) => act(async () => button(name).click())
const key = (target: Element | null, init: KeyboardEventInit) =>
  act(async () => {
    target?.dispatchEvent(
      new KeyboardEvent('keydown', {
        bubbles: true,
        cancelable: true,
        ...init,
      }),
    )
  })
const type = (at: HTMLElement | null | undefined, text: string) =>
  act(async () => {
    if (!at) throw new Error('No form')
    Object.getOwnPropertyDescriptor(
      Object.getPrototypeOf(at),
      'value',
    )?.set?.call(at, text)
    at.dispatchEvent(new Event('input', { bubbles: true }))
  })
const write = (text: string) => type(field(), text)
/** Draws rows as the renderer does: type, number in the diff. */
const draw = async (rows: Array<[type: string, row: number]>) => {
  const host = document.createElement('div')
  const shadow = host.attachShadow({ mode: 'open' })
  for (const [lineType, row] of rows) {
    const line = shadow.appendChild(document.createElement('div'))
    line.dataset.lineIndex = `${row},${row}`
    line.dataset.lineType = lineType
  }
  const renderer = {
    // OLD to NEW: one, -two, +TWO, three.
    getLineIndex: (line: number, side?: string) => {
      const row = (side === 'deletions' ? [0, 1, 3] : [0, 2, 3])[line - 1]
      return row === undefined ? undefined : [row, row]
    },
    setSelectedLines: vi.fn(),
  }
  await act(async () => {
    options().onPostRender?.(host, renderer as never, 'update')
  })
  const marked = () =>
    [...shadow.children].flatMap((line, at) =>
      line.hasAttribute('data-selected-line') ? [at] : [],
    )
  return { renderer, marked }
}
const ROWS: Array<[string, number]> = [
  ['context', 0],
  ['change-deletion', 1],
  ['change-addition', 2],
  ['context', 3],
]
const LINE_2: SelectedLineRange = { start: 2, end: 2, side: 'additions' }

describe('comments on a FileDiff', () => {
  it.each([
    ['without the prop', { commenting: undefined }],
    ['while it is edited', { edit: true }],
    ['while it is folded', { collapsed: true }],
  ])('has nothing of them %s', async (_, props) => {
    await show(props)
    expect(document.querySelector('button')).toBeNull()
    expect(options().enableGutterUtility).toBeUndefined()
    expect(drawn().lineAnnotations).toBeUndefined()
  })

  it('opens a form under the chosen lines and hands over what was written', async () => {
    await show()
    await choose({ start: 3, end: 2, side: 'additions' })
    expect(under()).toBe('additions-3')
    expect(chosen()).toEqual(['2', '3'])
    expect(document.activeElement).toBe(field())
    expect(button('Add to chat').disabled).toBe(true)
    await write('  Why? ')
    await press('Add to chat')
    expect(onAdd).toHaveBeenCalledExactlyOnceWith({
      side: 'new',
      first: 2,
      last: 3,
      lines: ['TWO', 'three'],
      changed: false,
      comment: 'Why?',
    })
    expect(field()).toBeNull()
  })

  it('keeps a drag over both versions to the one it began on', async () => {
    await show()
    await choose(
      { start: 1, side: 'deletions', end: 2, endSide: 'additions' },
      { start: 1, side: 'deletions', end: 2 },
    )
    expect(chosen()).toEqual(['1', '2'])
    expect(under()).toBe('deletions-2')
    await write('Keep it')
    await key(field(), { key: 'Enter', metaKey: true })
    expect(onAdd.mock.calls[0][0]).toMatchObject({
      side: 'old',
      lines: ['one', 'two'],
    })
  })

  it('takes lines by their numbers, and stays where it is meanwhile', async () => {
    await show()
    await press('Comment on lines')
    await placed()
    expect(under()).toBe('additions-0')
    expect(document.activeElement).toBe(number('From line'))
    expect(said()).toBe('Choose from lines 1 to 3.')
    await write('Why?')
    expect(button('Add to chat').disabled).toBe(true)

    await type(number('From line'), '2')
    await type(number('to line'), '4')
    expect(button('Add to chat').disabled).toBe(true)
    await type(number('to line'), '3')
    expect(said()).toBe('')
    expect(under()).toBe('additions-0')
    await act(async () => old()?.click())
    await press('Add to chat')
    expect(onAdd.mock.calls[0][0]).toMatchObject({
      side: 'old',
      first: 2,
      last: 3,
      lines: ['two', 'three'],
    })
  })

  it('asks for the version only where there are two', async () => {
    await show({ after: '' })
    await press('Comment on lines')
    expect(old()).toBeNull()
    expect(under()).toBe('deletions-0')
    await type(number('From line'), '1')
    await type(number('to line'), '1')
    await write('Why?')
    await press('Add to chat')
    expect(onAdd.mock.calls[0][0]).toMatchObject({
      side: 'old',
      lines: ['one'],
    })
  })

  it('goes to the form that is open, with its lines as they are', async () => {
    await show()
    await choose(LINE_2)
    await write('Why?')
    await press('Comment on lines')
    await placed()
    expect(document.activeElement).toBe(number('From line'))
    expect(chosen()).toEqual(['2', '2'])
    expect(field()?.value).toBe('Why?')
  })

  it('says what onAdd answers and keeps the comment, until it is changed', async () => {
    onAdd.mockResolvedValue('It was copied.')
    await show()
    await choose(LINE_2)
    await write('Why?')
    await press('Add to chat')
    expect(field()?.value).toBe('Why?')
    expect(said()).toBe('It was copied.')
    expect(button('Add to chat').disabled).toBe(false)
    await write('Why so?')
    expect(said()).toBe('')
  })

  it('adds with Ctrl+Enter only, never an empty one or while composing', async () => {
    await show()
    await choose(LINE_2)
    await key(field(), { key: 'Enter', ctrlKey: true })
    await write('Why?')
    await key(field(), { key: 'Enter' })
    await key(field(), { key: 'Enter', ctrlKey: true, isComposing: true })
    expect(onAdd).not.toHaveBeenCalled()
    await key(field(), { key: 'Enter', ctrlKey: true })
    expect(onAdd).toHaveBeenCalledTimes(1)
  })

  it('closes an empty form with Escape, never one with text', async () => {
    await show()
    await choose(LINE_2)
    await key(field(), { key: 'Escape' })
    expect(field()).toBeNull()
    expect(document.activeElement).toBe(button('Comment on lines'))

    await choose(LINE_2)
    await write('Why?')
    await key(field(), { key: 'Escape' })
    expect(field()?.value).toBe('Why?')
    await press('Discard')
    expect(field()).toBeNull()
  })

  it('brings back what was half written, without taking the caret', async () => {
    await show()
    await choose(LINE_2)
    await write('Half a')
    await act(async () => root.render(null))
    expect(field()).toBeNull()
    await show()
    await placed()
    expect(field()?.value).toBe('Half a')
    expect(document.activeElement).toBe(document.body)
  })

  it('goes along when lines are put in above', async () => {
    await show()
    await choose(LINE_2)
    await write('Why?')
    await show({ after: 'zero\none\nTWO\nthree\n' })
    expect(chosen()).toEqual(['3', '3'])
    expect(under()).toBe('additions-3')
    expect(said()).toBe('')
    await press('Add to chat')
    expect(onAdd.mock.calls[0][0]).toMatchObject({
      first: 3,
      last: 3,
      lines: ['TWO'],
      changed: false,
    })
  })

  it('says when its lines have changed, and hands them over as they were', async () => {
    await show()
    await choose({ start: 3, end: 3, side: 'additions' })
    await write('Why?')
    await show({ after: 'one\nTWO\nfour\n' })
    expect(said()).toContain('These lines have changed.')
    await press('Add to chat')
    expect(onAdd.mock.calls[0][0]).toMatchObject({
      lines: ['three'],
      changed: true,
    })
  })

  it('stays, above the diff, when nothing differs any more', async () => {
    await show()
    await draw(ROWS)
    await choose(LINE_2)
    await write('Why?')
    await show({ before: NEW })
    await draw([])
    expect(field()?.value).toBe('Why?')
    expect(under()).toBe('additions-0')
  })

  it('is the same form above the diff while its line is folded away', async () => {
    await show()
    await choose(LINE_2)
    const form = field()
    await draw(ROWS.slice(0, 1))
    expect(under()).toBe('additions-0')
    expect(field()).toBe(form)
    expect(document.activeElement).toBe(form)
    await draw(ROWS)
    expect(under()).toBe('additions-2')
  })

  it('marks its lines and leaves the plus free for others', async () => {
    await show()
    const { renderer, marked } = await draw(ROWS)
    await choose({ start: 1, end: 2, side: 'additions' })
    expect(marked()).toEqual([0, 2])
    // The renderer pins the plus to what is selected in it.
    expect(renderer.setSelectedLines).toHaveBeenLastCalledWith(null)
    expect(drawn().selectedLines).toBeUndefined()
    await write('Why?')

    // Another line then takes the form along, with what is in it.
    await choose({ start: 3, end: 3, side: 'additions' })
    expect(marked()).toEqual([3])
    expect(field()?.value).toBe('Why?')
    await press('Discard')
    expect(marked()).toEqual([])
  })
})
