import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { AsSaid, replace } from './as-said'
import type { DictationStatus } from './dictation'
import { type DraftPlace, followDictation } from './held-place'
import { deliverTranscript } from './mic'

vi.mock('@iii-dev/console-ui', () => ({ IconButton: 'button' }))
const copied = vi.hoisted(() => vi.fn(async (_text: string) => true))
vi.mock('@iii-dev/console-ui/format', () => ({ copyText: copied }))

/** No DOM here: a field with the focus, or none. */
class Field {
  disabled = false
  readOnly = false
  isConnected = true
  constructor(private readonly chat: boolean) {}
  closest = (selector: string) => (this.chat && selector.includes('lexical') ? this : null)
}
const focus = (field: Field | null) => vi.stubGlobal('document', { activeElement: field })

beforeEach(() => {
  vi.useFakeTimers()
  copied.mockClear()
  vi.stubGlobal('HTMLElement', Field)
  vi.stubGlobal('HTMLTextAreaElement', Field)
  vi.stubGlobal('HTMLInputElement', class {})
  vi.stubGlobal('window', { setTimeout: vi.fn() })
  focus(null)
})
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals() })

function dictating() {
  let status: DictationStatus = 'idle'
  const listeners = new Set<() => void>()
  return {
    getState: () => ({ status }),
    subscribe: (listener: () => void) => { listeners.add(listener); return () => listeners.delete(listener) },
    to: (next: DictationStatus) => { status = next; for (const listener of listeners) listener() },
  }
}
const placeIn = (before: string, after: string) => {
  const place = {
    around: () => ({ before, after, code: false }),
    insert: vi.fn((_text: string, _dictation?: { heard: string }) => true),
    release: vi.fn(),
  }
  return place satisfies DraftPlace
}

describe('the place of a dictation', () => {
  it('is marked as it starts, once, and taken by who has the text', () => {
    const place = placeIn('', '')
    const holdPlace = vi.fn(() => place)
    const controller = dictating()
    const held = followDictation(controller, { holdPlace })
    controller.to('starting')
    controller.to('listening')
    controller.to('stopping')
    expect(holdPlace).toHaveBeenCalledOnce()
    controller.to('idle')
    expect(held.take()).toBe(place)
    vi.runAllTimers()
    expect(place.release).not.toHaveBeenCalled()
    expect(held.take()).toBeNull()
  })

  it('is given up when nobody takes it, and by the next dictation', () => {
    const [first, second] = [placeIn('', ''), placeIn('', '')]
    const holdPlace = vi.fn().mockReturnValueOnce(first).mockReturnValueOnce(second)
    const controller = dictating()
    const held = followDictation(controller, { holdPlace })
    controller.to('starting')
    controller.to('idle')
    controller.to('starting')
    expect(first.release).toHaveBeenCalledOnce()
    vi.runAllTimers()
    // The first one's end takes nothing from the second.
    expect(second.release).not.toHaveBeenCalled()
    controller.to('error')
    vi.runAllTimers()
    expect(second.release).toHaveBeenCalledOnce()
    held.dispose()
  })

  it('waits for the text of a stop in which one sentence failed', () => {
    const place = placeIn('', '')
    const controller = { ...dictating(), lastEndDiscarded: () => false }
    const held = followDictation(controller, { holdPlace: () => place })
    for (const status of ['starting', 'stopping', 'error'] as const) controller.to(status)
    vi.advanceTimersByTime(60_000)
    expect(place.release).not.toHaveBeenCalled()
    expect(held.take()).toBe(place)
  })

  it('is given up at once when the dictation is thrown away', () => {
    const place = placeIn('', '')
    const controller = { ...dictating(), lastEndDiscarded: () => true }
    followDictation(controller, { holdPlace: () => place })
    controller.to('starting')
    controller.to('idle')
    vi.advanceTimersByTime(1)
    expect(place.release).toHaveBeenCalledOnce()
  })

  it('is not marked for who types in another field, or on an old console', () => {
    const holdPlace = vi.fn(() => placeIn('', ''))
    const controller = dictating()
    const held = followDictation(controller, { holdPlace })
    focus(new Field(false))
    controller.to('starting')
    expect(holdPlace).not.toHaveBeenCalled()
    controller.to('idle')
    focus(new Field(true))
    controller.to('starting')
    expect(holdPlace).toHaveBeenCalledOnce()
    expect(held.take()).not.toBeNull()

    const old = dictating()
    const none = followDictation(old, {})
    old.to('starting')
    expect(none.take()).toBeNull()
  })
})

describe('the text', () => {
  it('goes to its place, fitted, with what was heard', async () => {
    const compose = vi.fn()
    const place = placeIn('Please check ', 'and go home')
    focus(new Field(false))
    const onTyped = vi.fn()
    expect(await deliverTranscript({ chat: { compose } }, 'The log.', null, onTyped, { place, heard: 'uh the log' })).toBe('composer')
    expect(place.insert).toHaveBeenCalledWith('the log ', { heard: 'uh the log' })
    expect(onTyped).toHaveBeenCalledWith('composer', null, place.around())
    expect(compose).not.toHaveBeenCalled()
  })

  it('goes to no other chat when its own is gone', async () => {
    const compose = vi.fn()
    const place = placeIn('', '')
    place.insert.mockReturnValue(false)
    expect(await deliverTranscript({ chat: { compose } }, 'The log.', null, undefined, { place, heard: 'the log' })).toBe('clipboard')
    expect(copied).toHaveBeenCalledWith('The log.')
    expect(compose).not.toHaveBeenCalled()
  })

  it('goes to the end on an old console, as before', async () => {
    const compose = vi.fn()
    expect(await deliverTranscript({ chat: { compose } }, 'The log.', null, undefined, null)).toBe('composer')
    expect(compose).toHaveBeenCalledWith({ text: 'The log. ' })
  })
})

it('swaps the dictation, not the same words behind it', () => {
  const field = Object.assign(new Field(false), {
    value: 'the log, the log and the log',
    focus: () => {},
    setSelectionRange: () => {},
    setRangeText(next: string, from: number, to: number) { this.value = this.value.slice(0, from) + next + this.value.slice(to) },
    dispatchEvent: () => true,
  })
  vi.stubGlobal('document', {})
  vi.stubGlobal('InputEvent', class {})
  const element = field as unknown as HTMLElement
  expect(replace(element, 'the log', 'uh the log', 1)).toBe(true)
  expect(field.value).toBe('the log, uh the log and the log')
  // Gone by now: the last one, as without a count.
  expect(replace(element, 'the log', 'X', 7)).toBe(true)
  expect(field.value).toBe('the log, uh the log and X')
  expect(new AsSaid().get()).toBeNull()
})
