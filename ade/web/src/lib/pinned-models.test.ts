// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest'
import type { ModelOption } from '@/types/chat'
import {
  loadPinnedModels,
  mergePinnedModels,
  movePinnedModel,
  pinModel,
  pinnedDefaultModel,
  pinnedModelsFor,
  savePinnedModels,
  unpinModel,
  withPinnedEffort,
} from './pinned-models'

const KEY = 'iii-chat-pinned-models'
const OPTIONS: ModelOption[] = [
  { id: 'anthropic::opus', label: 'opus' },
  { id: 'claude-code::opus', label: 'opus' },
  { id: 'openai::gpt-5', label: 'gpt-5' },
]

afterEach(() => localStorage.clear())

describe('the stored favorites', () => {
  it('carries favorites from before they had a harness over, in every harness that offers them', () => {
    const before = [
      { id: 'claude-code::opus', effort: 'high' },
      { id: 'openai::gpt-5', effort: 'default' },
    ]
    localStorage.setItem(KEY, JSON.stringify(before))
    const stored = loadPinnedModels()
    expect(pinnedModelsFor(stored, 'iii', OPTIONS)).toEqual(before)
    expect(
      pinnedModelsFor(stored, 'claude-code', [OPTIONS[1]]).map((p) => p.id),
    ).toEqual(['claude-code::opus'])
  })

  it('has no limit', () => {
    const many = Array.from({ length: 30 }, (_, n) => ({
      id: `openai::m${n}`,
      effort: 'default',
      harness: 'iii',
    }))
    savePinnedModels(many)
    expect(loadPinnedModels()).toEqual(many)
  })

  it('is empty before the first star, and for a value it cannot read', () => {
    expect(loadPinnedModels()).toEqual([])
    localStorage.setItem(KEY, '{broken')
    expect(loadPinnedModels()).toEqual([])
    localStorage.setItem(KEY, '[{"id":"a::1"},7,{"id":"a::2","effort":"low"}]')
    expect(loadPinnedModels()).toEqual([{ id: 'a::2', effort: 'low' }])
  })

  it("starts a new chat on iii's first favorite, not another harness's", () => {
    savePinnedModels([
      { id: 'claude-code::opus', effort: 'high', harness: 'claude-code' },
      { id: 'openai::gpt-5', effort: 'low', harness: 'iii' },
    ])
    expect(pinnedDefaultModel()?.id).toBe('openai::gpt-5')
  })
})

describe('the favorites one picker shows', () => {
  it('tells the same model in two harnesses apart', () => {
    const stored = [
      { id: 'claude-code::opus', effort: 'high', harness: 'claude-code' },
    ]
    expect(pinnedModelsFor(stored, 'iii', OPTIONS)).toEqual([])
    expect(pinnedModelsFor(stored, 'claude-code', OPTIONS)).toEqual(stored)
  })

  it('lists a model once when it is starred with and without a harness', () => {
    const stored = [
      { id: 'openai::gpt-5', effort: 'low' },
      { id: 'openai::gpt-5', effort: 'high', harness: 'iii' },
    ]
    expect(pinnedModelsFor(stored, 'iii', OPTIONS)).toEqual([stored[0]])
  })

  it('keeps the favorites it does not show when it changes the ones it does', () => {
    const away = { id: 'xai::grok', effort: 'default', harness: 'iii' }
    const other = { id: 'claude-code::opus', effort: 'max', harness: 'claude' }
    const a = { id: 'anthropic::opus', effort: 'default', harness: 'iii' }
    const b = { id: 'openai::gpt-5', effort: 'default', harness: 'iii' }
    const stored = [away, a, other, b]
    const shown = pinnedModelsFor(stored, 'iii', OPTIONS)
    expect(shown).toEqual([a, b])
    expect(mergePinnedModels(stored, shown, [b, a])).toEqual([
      away,
      b,
      other,
      a,
    ])
    expect(mergePinnedModels(stored, shown, [b])).toEqual([away, b, other])
    const c = { id: 'openai::gpt-6', effort: 'default', harness: 'iii' }
    expect(mergePinnedModels(stored, shown, [a, b, c])).toEqual([...stored, c])
  })
})

describe('star, unstar, move, effort', () => {
  const list = [
    { id: 'a::1', effort: 'default' },
    { id: 'a::2', effort: 'high' },
    { id: 'b::1', effort: 'default' },
  ]
  const ids = (next: { id: string }[]) => next.map((p) => p.id)

  it('stars at the end, or at an index, without doubling', () => {
    const c = { id: 'c::1', effort: 'low' }
    expect(ids(pinModel(list, c))).toEqual(['a::1', 'a::2', 'b::1', 'c::1'])
    expect(ids(pinModel(list, c, 0))).toEqual(['c::1', 'a::1', 'a::2', 'b::1'])
    expect(pinModel(list, { id: 'b::1', effort: 'medium' }, 0)).toEqual([
      { id: 'b::1', effort: 'medium' },
      list[0],
      list[1],
    ])
  })

  it('unstars and moves', () => {
    expect(ids(unpinModel(list, 'a::2'))).toEqual(['a::1', 'b::1'])
    expect(ids(movePinnedModel(list, 'b::1', 0))).toEqual([
      'b::1',
      'a::1',
      'a::2',
    ])
    expect(ids(movePinnedModel(list, 'a::1', 99))).toEqual([
      'a::2',
      'b::1',
      'a::1',
    ])
    expect(movePinnedModel(list, 'zz::9', 0)).toEqual(list)
  })

  it('remembers the effort a favorite was last used at', () => {
    expect(withPinnedEffort(list, 'a::1', 'high')[0].effort).toBe('high')
    expect(withPinnedEffort(list, 'nope::1', 'high')).toEqual(list)
  })
})
