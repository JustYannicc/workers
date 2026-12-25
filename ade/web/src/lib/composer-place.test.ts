// @vitest-environment jsdom
import { afterEach, expect, it, vi } from 'vitest'
import { registerComposer } from './composer-insert'
import {
  connectStoredDrafts,
  type EditorPlace,
  holdComposerPlace,
  type PlaceKeeper,
  registerPlaceKeeper,
  type SavedPlace,
} from './composer-place'

const undo: Array<() => void> = []
afterEach(() => {
  for (const each of undo.splice(0)) each()
})

/** An editor that only knows where its one place is. */
function box(id: string, chatId: string, start: string) {
  const state = { text: start, alive: true, subject: null as string | null }
  const at = (index: number): EditorPlace => ({
    alive: () => state.alive,
    around: () => ({
      before: state.text.slice(0, index),
      after: state.text.slice(index),
      code: false,
    }),
    insert: (words) => {
      if (!state.alive) throw new Error('written into a dead editor')
      state.text = state.text.slice(0, index) + words + state.text.slice(index)
    },
    saved: (): SavedPlace => {
      const around = {
        before: state.text.slice(0, index),
        after: state.text.slice(index),
      }
      return { text: state.text, start: around, end: around, behind: new Set() }
    },
    release: vi.fn(),
  })
  const keeper: PlaceKeeper = {
    chatId,
    element: () => null,
    hold: () => at(5),
    holdAt: (place) =>
      at(place ? place.start.before.length : state.text.length),
    text: () => state.text,
    subject: () => state.subject,
    focus: vi.fn(),
  }
  const off = [registerComposer(id, chatId), registerPlaceKeeper(id, keeper)]
  const leave = () => {
    for (const each of off.splice(0).reverse()) each()
  }
  undo.push(leave)
  return { state, keeper, leave }
}

it('moves to the editor that replaced the one it was marked in', () => {
  const { state, keeper } = box('b', 'one', 'Check now')
  const place = holdComposerPlace()
  state.alive = false
  const next = { ...state, alive: true }
  const old = keeper.holdAt
  keeper.holdAt = (saved) => {
    state.alive = true
    return old(saved)
  }
  expect(place?.around().before).toBe('Check')
  expect(place?.insert(' it')).toBe(true)
  expect(state.text).toBe('Check it now')
  expect(next.text).toBe('Check now')
})

it('copies words that waited in a chat deleted meanwhile', () => {
  const copied = vi.fn(async () => {})
  vi.stubGlobal('navigator', { clipboard: { writeText: copied } })
  undo.push(
    connectStoredDrafts({
      text: () => null,
      places: () => undefined,
      write: vi.fn(),
    }),
  )
  const { state, leave } = box('b', 'one', '')
  const place = holdComposerPlace()
  state.subject = 'queued'
  expect(place?.insert('the log')).toBe(true)
  expect(state.text).toBe('')
  leave()
  expect(copied).toHaveBeenCalledWith('the log')
  vi.unstubAllGlobals()
})
