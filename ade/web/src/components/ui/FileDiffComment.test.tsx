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
        {props.lineAnnotations?.map((on) => (
          <div key={on.lineNumber} data-under={`${on.side}-${on.lineNumber}`}>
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

const show = (
  { before = OLD, after = NEW, ...props }: Partial<FileDiffProps> & {
    before?: string
    after?: string
  } = {},
) =>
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
const choose = (range: SelectedLineRange) =>
  act(async () => {
    options().onGutterUtilityClick?.(range)
  })
const field = () => document.querySelector('textarea')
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
const write = (text: string) =>
  act(async () => {
    const at = field()
    if (!at) throw new Error('No form')
    Object.getOwnPropertyDescriptor(
      HTMLTextAreaElement.prototype,
      'value',
    )?.set?.call(at, text)
    at.dispatchEvent(new Event('input', { bubbles: true }))
  })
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
    expect(options().unsafeCSS).not.toContain('data-utility-button')
    expect(drawn().selectedLines).toBeUndefined()
    expect(drawn().lineAnnotations).toBeUndefined()
  })

  it('opens a form under the chosen lines and hands over what was written', async () => {
    await show()
    await choose({ start: 3, end: 2, side: 'additions' })
    expect(field()?.closest('[data-under]')?.getAttribute('data-under')).toBe(
      'additions-3',
    )
    expect(field()?.getAttribute('aria-label')).toBe(
      'Comment on a.ts, lines 2 to 3',
    )
    expect(document.activeElement).toBe(field())
    expect(drawn().selectedLines).toEqual({
      start: 2,
      end: 3,
      side: 'additions',
    })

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
    expect(drawn().selectedLines).toBeNull()
  })

  it('takes a removed line from the old side', async () => {
    await show()
    await choose({ start: 2, end: 2, side: 'deletions' })
    expect(field()?.getAttribute('aria-label')).toBe(
      'Comment on a.ts, old line 2',
    )
    await write('Keep it')
    await key(field(), { key: 'Enter', metaKey: true })
    expect(onAdd.mock.calls[0][0]).toMatchObject({
      side: 'old',
      lines: ['two'],
    })
  })

  it('keeps the form when the comment could not be taken', async () => {
    onAdd.mockResolvedValue(false)
    await show()
    await choose(LINE_2)
    await write('Why?')
    await press('Add to chat')
    expect(field()?.value).toBe('Why?')
    expect(button('Add to chat').disabled).toBe(false)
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

  it('closes an empty form with Escape, and only leaves one with text', async () => {
    await show()
    await choose(LINE_2)
    await key(field(), { key: 'Escape' })
    expect(field()).toBeNull()

    await choose(LINE_2)
    await write('Why?')
    await key(field(), { key: 'Escape' })
    expect(field()?.value).toBe('Why?')
    expect(document.activeElement).not.toBe(field())
    await press('Discard')
    expect(field()).toBeNull()
  })

  it('brings back what was half written, and not an empty form', async () => {
    await show()
    await choose(LINE_2)
    await write('Half a')
    await act(async () => root.render(null))
    expect(field()).toBeNull()
    await show()
    expect(field()?.value).toBe('Half a')
    // Nobody asked for the caret this time.
    expect(document.activeElement).not.toBe(field())

    await write('')
    await act(async () => root.render(null))
    await show()
    expect(field()).toBeNull()
  })

  it('says when its lines changed or are gone, and keeps the text', async () => {
    await show()
    await choose({ start: 3, end: 3, side: 'additions' })
    await write('Why?')
    await show({ after: 'one\nTWO\nfour\n' })
    expect(document.body.textContent).toContain('These lines have changed.')
    expect(field()?.closest('[data-under]')).not.toBeNull()

    await show({ after: 'one\n' })
    expect(document.body.textContent).toContain('These lines are gone.')
    expect(field()?.closest('[data-under]')).toBeNull()
    expect(field()?.value).toBe('Why?')
    await press('Add to chat')
    expect(onAdd.mock.calls[0][0]).toMatchObject({
      lines: ['three'],
      changed: true,
    })
  })

  it('stays when nothing differs any more, without marking a line', async () => {
    await show()
    await choose(LINE_2)
    await write('Why?')
    await show({ before: NEW })
    expect(field()?.value).toBe('Why?')
    expect(drawn().selectedLines).toBeNull()
  })

  it('moves over the diff while its line is folded away', async () => {
    await show()
    await choose(LINE_2)
    await write('Why?')
    const host = document.createElement('div')
    const shadow = host.attachShadow({ mode: 'open' })
    const redraw = (html: string) =>
      act(async () => {
        shadow.innerHTML = html
        options().onPostRender?.(host, undefined as never, 'update')
      })
    await redraw('<div data-line="9"></div>')
    expect(field()?.closest('[data-under]')).toBeNull()
    expect(field()?.value).toBe('Why?')
    await redraw(
      '<div data-line="2"></div><slot name="annotation-additions-2"></slot>',
    )
    expect(field()?.closest('[data-under]')).not.toBeNull()
  })

  it('chooses lines with the keyboard', async () => {
    await show()
    const start = button('Comment on a line')
    const said = () => document.querySelector('[role="status"]')?.textContent
    await act(async () => start.focus())
    await act(async () => start.click())
    expect(said()).toMatch(/^Line 2, removed, two\. Arrows move/)
    await key(start, { key: 'ArrowDown' })
    expect(said()).toMatch(/^Line 2, added, TWO\./)
    await key(start, { key: 'ArrowDown', shiftKey: true })
    expect(drawn().selectedLines).toMatchObject({ start: 2, end: 3 })
    await key(start, { key: 'Enter' })
    expect(field()?.getAttribute('aria-label')).toBe(
      'Comment on a.ts, lines 2 to 3',
    )
    expect(document.activeElement).toBe(field())
    // Back to where it began.
    await key(field(), { key: 'Escape' })
    expect(document.activeElement).toBe(button('Comment on a line'))

    await act(async () => start.click())
    await key(start, { key: 'Escape' })
    expect(said()).toBe('')
    expect(field()).toBeNull()
  })

  it('steps over the lines that are folded away', async () => {
    const lines = Array.from({ length: 40 }, (_, at) => `line ${at + 1}`)
    const changed = lines.map((line, at) =>
      at === 4 || at === 29 ? `${line}!` : line,
    )
    const files = { before: lines.join('\n'), after: changed.join('\n') }
    const said = () => document.querySelector('[role="status"]')?.textContent
    await show(files)
    const start = button('Comment on a line')
    await act(async () => start.click())
    for (let at = 0; at < 6; at++) await key(start, { key: 'ArrowDown' })
    expect(said()).toMatch(/^Line 26, line 26\./)
    // A comment is on lines in a row.
    await key(start, { key: 'ArrowUp', shiftKey: true })
    expect(said()).toMatch(/^Line 26, line 26\./)
  })
})
