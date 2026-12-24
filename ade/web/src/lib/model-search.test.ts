import { describe, expect, it } from 'vitest'
import { oneSlipApart, searchModels } from './model-search'

const MODELS = [
  ['GPT-6.3 Astra', 'openai::gpt-6.3-astra', 'OpenAI', 'iii'],
  ['GPT-6.2 Astra', 'openai::gpt-6.2-astra', 'OpenAI', 'iii'],
  ['GPT-6 Luna', 'openai::gpt-6-luna', 'OpenAI', 'iii'],
  ['Opus 5.6', 'anthropic::claude-opus-5-6', 'Anthropic', 'iii'],
  ['GPT-6.3 Astra', 'codex::gpt-6.3-astra', 'OpenAI', 'Codex'],
  ['Opus 5.6', 'claude-code::opus', 'Claude Code', 'Claude Code'],
]
const find = (query: string, favorite = '') =>
  searchModels(MODELS, query, (texts) => ({
    texts,
    favorite: texts[1] === favorite,
  })).map((texts) => texts[1])

describe('searchModels', () => {
  it('keeps the order for an empty query', () => {
    expect(find('  ')).toEqual(MODELS.map((texts) => texts[1]))
  })

  it('finds the models of a harness by its name', () => {
    expect(find('codex')).toEqual(['codex::gpt-6.3-astra'])
    expect(find('claude code')[0]).toBe('claude-code::opus')
  })

  it.each(['gpt6 luna', 'gpt-6-luna', 'GPT 6 Luna'])(
    'finds GPT-6 Luna written as %s',
    (query) => {
      expect(find(query)).toEqual(['openai::gpt-6-luna'])
    },
  )

  it('takes words in any order, each of which has to match', () => {
    expect(find('astra 6.3')).toEqual([
      'openai::gpt-6.3-astra',
      'codex::gpt-6.3-astra',
    ])
    expect(find('astra opus')).toEqual([])
  })

  it.each(['asrta', 'astrra', 'asta', 'estra', 'asrt'])(
    'finds Astra for the typo %s',
    (typo) => {
      expect(find(typo)).toHaveLength(3)
    },
  )

  it('does not guess at numbers or short words', () => {
    expect(find('6.4')).toEqual([])
    expect(find('gtp')).toEqual([])
    expect(find('nothing here')).toEqual([])
  })

  it('puts an exact name first, then the better place, then a favorite', () => {
    expect(find('gpt-6 luna')[0]).toBe('openai::gpt-6-luna')
    expect(find('opus', 'claude-code::opus')[0]).toBe('claude-code::opus')
    expect(find('opus')[0]).toBe('anthropic::claude-opus-5-6')
  })

  it('ignores accents', () => {
    expect(
      searchModels(['Café Pro'], 'cafe', (name) => ({ texts: [name] })),
    ).toEqual(['Café Pro'])
  })
})

describe('oneSlipApart', () => {
  it('allows one slip and no more', () => {
    expect(oneSlipApart('luna', 'luna')).toBe(true)
    expect(oneSlipApart('lnua', 'luna')).toBe(true)
    expect(oneSlipApart('lnau', 'luna')).toBe(false)
    expect(oneSlipApart('lu', 'luna')).toBe(false)
  })
})
