import { describe, expect, it } from 'vitest'
import { catalogRowsToModelOptions, parseModelRows } from '@/lib/models-catalog'
import type { ModelOption } from '@/types/chat'
import {
  chatFields,
  parseNewChats,
  parseProjectNewChats,
  toSelection,
} from './new-chats'

const ASTRA: ModelOption = {
  id: 'openai-codex::astra',
  label: 'Astra',
  reasoningEfforts: [{ effort: 'low' }, { effort: 'persistent' }],
  speeds: [{ speed: 'fast' }],
}

describe('what new chats start on', () => {
  it('is null on a harness without it, and leaves out what it can’t read', () => {
    expect(parseNewChats({ descriptions: {} })).toBeNull()
    expect(parseNewChats(null)).toBeNull()
    expect(
      parseNewChats({
        new_chats: {
          default: {
            harness: 'iii',
            model: 'p::m',
            options: [{ id: 'effort', value: 'high' }, { id: 1 }, null],
          },
          fallback: { harness: 'iii' },
        },
      }),
    ).toEqual({
      default: {
        harness: 'iii',
        model: 'p::m',
        options: [{ id: 'effort', value: 'high' }],
      },
      fallback: null,
    })
  })

  it('of a project follows the global one unless it names a model', () => {
    const own = { harness: 'iii', model: 'p::m' }
    expect(parseProjectNewChats({ mode: 'set', default: own })).toEqual({
      mode: 'set',
      default: own,
    })
    for (const raw of [undefined, { mode: 'inherit' }, { mode: 'set' }, 'x'])
      expect(parseProjectNewChats(raw)).toEqual({ mode: 'inherit' })
  })

  it('goes to a chat’s fields and back without a loss', () => {
    const chosen = { thinkingLevel: 'persistent', speed: 'fast' }
    const stored = toSelection('acp-codex', ASTRA, chosen)
    expect(stored).toEqual({
      harness: 'acp-codex',
      model: ASTRA.id,
      options: [
        { id: 'effort', value: 'persistent' },
        { id: 'fastMode', value: true },
      ],
    })
    expect(chatFields(stored.options)).toMatchObject(chosen)
    // Nothing chosen is nothing stored: the model's own, also a later one.
    expect(
      toSelection('iii', ASTRA, {
        thinkingLevel: 'default',
        speed: 'standard',
      }),
    ).toEqual({ harness: 'iii', model: ASTRA.id })
    expect(chatFields()).toEqual({
      thinkingLevel: 'default',
      speed: 'standard',
      modelOptions: [],
    })
  })
})

it('knows a model with a price from a free or local one', () => {
  const priced = (pricing?: unknown) =>
    catalogRowsToModelOptions(
      parseModelRows([{ id: 'm', provider: 'p', pricing }]),
    )[0].priced
  expect(priced({ input: 5, output: 0 })).toBe(true)
  expect(priced({ input: 0, output: 0 })).toBeUndefined()
  expect(priced(null)).toBeUndefined()
  expect(priced()).toBeUndefined()
})
