// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  DEFAULT_SIDEBAR_ROW_LAYOUT,
  type SidebarRowLayout,
  type SidebarRowLine,
} from '@/lib/sidebar-row-layout'
import {
  readSidebarRowLayout,
  SIDEBAR_ROW_LAYOUT_KEY,
  saveSidebarRowLayout,
} from '@/lib/sidebar-row-layout-store'
import type { Conversation } from '@/types/chat'
import { SidebarRowLayoutRow } from './SidebarRowLayoutRow'

const onSample = vi.fn()
const renderRow = vi.fn(
  (conversation: Conversation, layout: SidebarRowLayout) => (
    <button type="button" data-sample="" onClick={onSample}>
      {conversation.title} {layout.top.map((token) => token.id).join(' ')}
    </button>
  ),
)

let host: HTMLDivElement
let root: Root

/* Lanes 40px apart, their chips 100px wide side by side: jsdom lays nothing out. */
const LANE = 40
const CHIP = 100
function fakeRect(this: HTMLElement): DOMRect {
  const rect = (left: number, top: number, width: number, height: number) =>
    ({
      left,
      top,
      width,
      height,
      x: left,
      y: top,
      right: left + width,
      bottom: top + height,
    }) as DOMRect
  const lane = this.closest<HTMLElement>('[data-layout-line]')
  if (!lane) return rect(0, 0, 0, 0)
  const lanes = [...document.querySelectorAll('[data-layout-line]')]
  const top = lanes.indexOf(lane) * (LANE + 10)
  if (this === lane) return rect(0, top, 1000, LANE)
  const chips = [...lane.querySelectorAll('[data-layout-key]')]
  return rect(chips.indexOf(this) * CHIP, top + 5, CHIP, 30)
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(
    fakeRect,
  )
  act(() => saveSidebarRowLayout(DEFAULT_SIDEBAR_ROW_LAYOUT))
  onSample.mockClear()
  renderRow.mockClear()
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
  act(() => root.render(<SidebarRowLayoutRow renderRow={renderRow} />))
})
afterEach(() => {
  act(() => root.unmount())
  host.remove()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

const button = (name: string, within: ParentNode = document) =>
  [...within.querySelectorAll('button')].find(
    (b) => b.getAttribute('aria-label') === name || b.textContent === name,
  )

async function openEditor() {
  await act(async () => button('Customize')?.click())
  const dialog = document.querySelector<HTMLElement>('[role="dialog"]')
  if (!dialog) throw new Error('the editor did not open')
  return dialog
}

const shown = (line: SidebarRowLine) =>
  [
    ...document.querySelectorAll<HTMLElement>(
      `[data-layout-line="${line}"] [data-layout-key]`,
    ),
  ].map((chip) => chip.dataset.layoutKey)

const chip = (key: string) => {
  const found = document.querySelector<HTMLElement>(
    `[data-layout-key="${key}"]`,
  )
  if (!found) throw new Error(`no chip ${key}`)
  return found
}

const press = (key: string, on: Element) =>
  act(async () => {
    on.dispatchEvent(
      new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }),
    )
  })

const saved = (line: SidebarRowLine) =>
  readSidebarRowLayout()[line].map((token) => token.id)

const said = () => document.body.textContent ?? ''

const pointer = (type: string, x: number, y: number) =>
  new PointerEvent(type, {
    bubbles: true,
    cancelable: true,
    pointerId: 1,
    pointerType: 'mouse',
    isPrimary: true,
    button: type === 'pointermove' ? -1 : 0,
    buttons: type === 'pointerup' ? 0 : 1,
    clientX: x,
    clientY: y,
  })

/** Where a point in a lane is, `chips` chips in. */
const spot = (line: SidebarRowLine, chips: number): [number, number] => [
  chips * CHIP + 1,
  ['top', 'middle', 'bottom', 'hidden'].indexOf(line) * (LANE + 10) + 20,
]

async function pickUp(key: string, to: [number, number]) {
  const rect = chip(key).getBoundingClientRect()
  const from: [number, number] = [rect.left + 10, rect.top + 10]
  await act(async () => {
    chip(key).dispatchEvent(pointer('pointerdown', ...from))
  })
  await act(async () => {
    document.body.dispatchEvent(pointer('pointermove', from[0] + 6, from[1]))
  })
  await act(async () => {
    document.body.dispatchEvent(pointer('pointermove', ...to))
  })
}
/** A release, and the click the browser sends after it. */
const letGo = (at: [number, number]) =>
  act(async () => {
    document.body.dispatchEvent(pointer('pointerup', ...at))
    document.body.click()
  })

describe('the settings row', () => {
  it('offers a reset only for a layout of one’s own', () => {
    expect(button('Reset chat rows to default')).toBeUndefined()
    act(() =>
      saveSidebarRowLayout({
        ...DEFAULT_SIDEBAR_ROW_LAYOUT,
        keepLines: ['middle', 'bottom'],
      }),
    )
    act(() => button('Reset chat rows to default')?.click())
    expect(localStorage.getItem(SIDEBAR_ROW_LAYOUT_KEY)).toBeNull()
    expect(button('Reset chat rows to default')).toBeUndefined()
  })
})

describe('the editor', () => {
  it('shows every line, without the items iii has no data for', async () => {
    await openEditor()
    expect(shown('top')).toEqual([
      'projectIcon',
      'projectName',
      'spacer-0',
      'time',
    ])
    expect(shown('bottom')).toEqual([
      'spacer-1',
      'subagents',
      'pullRequest',
      'issues',
      'agents',
    ])
    expect(shown('hidden')).toEqual(['branch'])
  })

  it('moves an item with the arrow keys, says so and keeps the focus on it', async () => {
    await openEditor()
    chip('time').focus()
    await press('ArrowDown', chip('time'))
    expect(shown('middle')).toEqual(['title', 'time'])
    expect(said()).toContain(
      'Time and status moved to Middle, position 2 of 2.',
    )
    expect(document.activeElement).toBe(chip('time'))
    await press('ArrowLeft', chip('time'))
    expect(shown('middle')).toEqual(['time', 'title'])
    // The two the editor does not show are still where they were.
    await press('ArrowDown', chip('time'))
    expect(shown('bottom')[0]).toBe('time')
    expect(saved('bottom')).toContain('environment')
    expect(saved('bottom')).toContain('terminals')
  })

  it('never hides the title', async () => {
    await openEditor()
    await press('ArrowDown', chip('title'))
    expect(saved('bottom')).toContain('title')
    await press('ArrowDown', chip('title'))
    expect(saved('hidden')).not.toContain('title')
  })

  it('adds a spacer, and removes one that is hidden', async () => {
    const dialog = await openEditor()
    act(() => button('Spacer', dialog)?.click())
    expect(shown('bottom')).toHaveLength(6)
    expect(shown('bottom').at(-1)).toBe('spacer-2')
    await press('ArrowDown', chip('spacer-2'))
    expect(said()).toContain('Removed Spacer.')
    expect(shown('bottom')).toHaveLength(5)
    expect(localStorage.getItem(SIDEBAR_ROW_LAYOUT_KEY)).toBeNull()
  })

  it('drops an item where the mark is', async () => {
    await openEditor()
    await pickUp('branch', spot('bottom', 2))
    const mark = document.querySelector('[data-insertion-mark]')
    expect(
      mark?.closest('[data-layout-line]')?.getAttribute('data-layout-line'),
    ).toBe('bottom')
    // Nothing moves before the release.
    expect(shown('hidden')).toEqual(['branch'])
    await letGo(spot('bottom', 2))
    expect(shown('bottom')).toEqual([
      'spacer-1',
      'subagents',
      'branch',
      'pullRequest',
      'issues',
      'agents',
    ])
    expect(document.querySelector('[data-insertion-mark]')).toBeNull()
    expect(said()).toContain('Dropped Branch and worktree.')
    // The click that ends a drag is not one beside the dialog.
    expect(document.querySelector('[role="dialog"]')).not.toBeNull()
  })

  it('puts the item back on Escape and outside the lanes, and stays open', async () => {
    await openEditor()
    await pickUp('time', spot('hidden', 0))
    await press('Escape', document.body)
    await letGo(spot('hidden', 0))
    expect(shown('top')).toContain('time')
    expect(document.querySelector('[role="dialog"]')).not.toBeNull()
    await pickUp('time', [5, 900])
    await letGo([5, 900])
    expect(shown('top')).toContain('time')
    expect(said()).toContain('Put Time and status back.')
  })

  it('keeps every line for rows of the same height', async () => {
    const dialog = await openEditor()
    const radios = [...dialog.querySelectorAll<HTMLElement>('[role="radio"]')]
    await act(async () => radios[1].click())
    expect(readSidebarRowLayout().keepLines).toEqual(['middle', 'bottom'])
    await act(async () => button('Reset', dialog)?.click())
    expect(readSidebarRowLayout().keepLines).toEqual([])
    expect(document.activeElement).toBe(button('Done', dialog))
  })
})

describe('the preview', () => {
  it('draws samples with the caller’s row and the layout as it is stored', async () => {
    const dialog = await openEditor()
    expect(dialog.querySelectorAll('[data-sample]')).toHaveLength(7)
    expect(renderRow.mock.lastCall?.[1]).toBe(readSidebarRowLayout())
    await press('ArrowDown', chip('time'))
    expect(renderRow.mock.lastCall?.[1]).toBe(readSidebarRowLayout())
  })

  it('lets nothing on a sample act', async () => {
    const dialog = await openEditor()
    const sample = dialog.querySelector<HTMLElement>('[data-sample]')
    act(() => sample?.click())
    expect(onSample).not.toHaveBeenCalled()
  })

  it('draws another mix, and its width follows the keys and resets', async () => {
    const dialog = await openEditor()
    const first = dialog.querySelector('[data-row-preview]')?.textContent
    act(() => button('Randomize', dialog)?.click())
    expect(dialog.querySelector('[data-row-preview]')?.textContent).not.toBe(
      first,
    )

    const handle = dialog.querySelector<HTMLElement>('[role="separator"]')
    const box = handle?.parentElement?.parentElement
    if (!handle || !box) throw new Error('no width handle')
    Object.defineProperty(box, 'clientWidth', { value: 270 })
    const width = () => handle.getAttribute('aria-valuenow')
    expect(width()).toBe('220')
    await press('ArrowRight', handle)
    expect(width()).toBe('236')
    // No wider than the box around it.
    await press('ArrowRight', handle)
    expect(width()).toBe('238')
    act(() => {
      handle.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))
    })
    expect(width()).toBe('220')
  })
})
