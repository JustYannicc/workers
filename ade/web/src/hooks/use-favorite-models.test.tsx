// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import {
  loadPinnedModels,
  type PinnedModel,
  savePinnedModels,
} from '@/lib/pinned-models'
import { loadLastModel } from '@/lib/storage'
import { type FavoriteModels, useFavoriteModels } from './use-favorite-models'

;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

const OPTIONS = ['a::1', 'a::2', 'a::3', 'a::4'].map((id) => ({
  id,
  label: id,
}))
const entry = (id: string, harness?: string): PinnedModel => ({
  id,
  effort: 'default',
  ...(harness ? { harness } : {}),
})
/** A provider that is away, and another harness: neither is shown here. */
const HIDDEN = [entry('gone::1', 'iii'), entry('a::1', 'claude-code')]

let root: Root
let favorites: FavoriteModels
function Probe({
  harness,
  options = OPTIONS,
}: {
  harness: string
  options?: typeof OPTIONS
}) {
  favorites = useFavoriteModels(harness, options)
  return null
}
const open = (harness = 'iii') =>
  act(() => root.render(<Probe harness={harness} />))
const stored = () => loadPinnedModels().map(({ id }) => id)

beforeEach(() => {
  localStorage.clear()
  savePinnedModels([
    HIDDEN[0],
    entry('a::2', 'iii'),
    HIDDEN[1],
    entry('a::3', 'iii'),
  ])
  root = createRoot(document.createElement('div'))
})
afterEach(() => act(() => root.unmount()))

describe('useFavoriteModels', () => {
  it('keeps what it does not show through every change', () => {
    open()
    expect(favorites.pinned.map(({ id }) => id)).toEqual(['a::2', 'a::3'])
    act(() => favorites.toggle('a::4', 'high'))
    act(() => favorites.toggle('a::2', 'default'))
    expect(loadPinnedModels()).toEqual([
      ...HIDDEN,
      entry('a::3', 'iii'),
      { id: 'a::4', effort: 'high', harness: 'iii' },
    ])
  })

  it('a star changes no starting model, putting another one first does', () => {
    open()
    localStorage.setItem('iii-chat-last-model', 'a::9')
    act(() => favorites.toggle('a::2', 'default'))
    expect(loadLastModel()).toBe('a::9')
    act(() => favorites.arrange([entry('a::4'), ...favorites.pinned]))
    expect(loadLastModel()).toBe('a::4')
  })

  it("arranging another harness's favorites leaves iii's new chats alone", () => {
    localStorage.setItem('iii-chat-last-model', 'a::9')
    open('claude-code')
    act(() => favorites.arrange([entry('a::4'), ...favorites.pinned]))
    expect(loadLastModel()).toBe('a::9')
    expect(loadPinnedModels()).toContainEqual(entry('a::4', 'claude-code'))
  })

  it('keeps a model in iii that is starred again in another harness', () => {
    savePinnedModels(['a::1', 'a::2', 'a::3'].map((id) => entry(id)))
    open('claude-code')
    act(() => favorites.toggle('a::1', 'default'))
    open()
    act(() => favorites.toggle('a::1', 'default'))
    open('claude-code')
    act(() => favorites.toggle('a::1', 'default'))
    open()
    act(() => favorites.arrange([...favorites.pinned].reverse()))
    expect(favorites.pinned.map(({ id }) => id)).toEqual([
      'a::1',
      'a::3',
      'a::2',
    ])
    act(() => favorites.toggle('a::1', 'default'))
    expect(favorites.pinned.map(({ id }) => id)).toEqual(['a::3', 'a::2'])
    open('claude-code')
    expect(favorites.pinned.map(({ id }) => id)).toContain('a::1')
  })
})

describe('a star taken off and put back', () => {
  const twice = (id: string) => {
    act(() => favorites.toggle(id, 'default'))
    act(() => favorites.toggle(id, 'default'))
  }

  it('is the same favorite again: its place, its effort, its harness', () => {
    const list = [
      { ...entry('a::1'), effort: 'high' },
      { ...entry('a::2', 'iii'), effort: 'low' },
      entry('a::3', 'iii'),
    ]
    savePinnedModels(list)
    open()
    twice('a::2')
    // Shared with every harness before, and still shared.
    twice('a::1')
    expect(loadPinnedModels()).toEqual(list)
    // Both gone, and back in the other order.
    act(() => favorites.toggle('a::1', 'default'))
    act(() => favorites.toggle('a::2', 'default'))
    act(() => favorites.toggle('a::1', 'default'))
    act(() => favorites.toggle('a::2', 'default'))
    expect(loadPinnedModels()).toEqual(list)
  })

  it('survives what happens in between', () => {
    const list = ['a::1', 'a::2', 'a::3'].map((id) => entry(id, 'iii'))
    savePinnedModels(list)
    open()
    // Another star comes and goes, and the others change places.
    act(() => favorites.toggle('a::1', 'default'))
    act(() => favorites.toggle('a::4', 'default'))
    act(() => favorites.toggle('a::4', 'default'))
    act(() => favorites.arrange([...favorites.pinned].reverse()))
    act(() => favorites.toggle('a::1', 'default'))
    expect(stored()).toEqual(['a::1', 'a::3', 'a::2'])
  })

  it('comes back when the model is dropped in Manage models too', () => {
    const list = ['a::1', 'a::2', 'a::3'].map((id) => entry(id, 'iii'))
    savePinnedModels(list)
    open()
    act(() => favorites.toggle('a::3', 'default'))
    act(() => favorites.arrange([...favorites.pinned, entry('a::3')]))
    expect(loadPinnedModels()).toEqual(list)
  })

  it('stays with the harness it was taken away in', () => {
    savePinnedModels([entry('a::1')])
    open()
    act(() => favorites.toggle('a::1', 'default'))
    open('claude-code')
    act(() => favorites.toggle('a::1', 'default'))
    expect(loadPinnedModels()).toEqual([entry('a::1', 'claude-code')])
  })

  it('goes back before a favorite whose provider is away', () => {
    savePinnedModels([entry('a::1', 'iii'), HIDDEN[0]])
    open()
    twice('a::1')
    expect(stored()).toEqual(['a::1', 'gone::1'])
  })
})
