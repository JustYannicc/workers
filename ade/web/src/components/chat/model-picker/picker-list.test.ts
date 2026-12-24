import { describe, expect, it } from 'vitest'
import { ALL_HARNESS_CAPABILITIES, type HarnessEntry } from '@/lib/harnesses'
import type { ProviderListEntry } from '@/lib/models-catalog'
import type { ModelOption } from '@/types/chat'
import {
  favoriteRows,
  fromTwoProviders,
  type HarnessList,
  harnessRows,
  isFavorite,
  searchRows,
} from './picker-list'

const harness = (id: string, name: string): HarnessEntry => ({
  id,
  name,
  description: '',
  worker: id,
  state: 'ready',
  capabilities: ALL_HARNESS_CAPABILITIES,
})
const provider = (id: string, over = {}): ProviderListEntry => ({
  id,
  display_name: id,
  supports_model_listing: true,
  credential_env_var: `${id.toUpperCase()}_KEY`,
  configured: true,
  available: true,
  ...over,
})
const model = (id: string, label: string, over = {}): ModelOption => ({
  id,
  label,
  ...over,
})

const III: HarnessList = {
  harness: harness('iii', 'iii'),
  providers: [provider('acme'), provider('dune', { configured: false })],
  options: [
    model('acme::big', 'big 2'),
    model('acme::old', 'big 1', { older: true }),
    model('borealis::sky', 'sky 1'),
  ],
}
const AGENT: HarnessList = {
  harness: harness('acp-codex', 'Codex'),
  providers: [provider('acme')],
  options: [model('acme::big', 'big 2'), model('acme::mini', 'mini 2')],
}
const LISTS = [III, AGENT]
const keys = (rows: { key: string }[]) => rows.map((row) => row.key)

describe('favorites', () => {
  it('lists them in the person’s order, each in its harness', () => {
    const rows = favoriteRows(
      [
        { id: 'acme::mini', effort: 'high', harness: 'acp-codex' },
        { id: 'acme::big', effort: 'low', harness: 'iii' },
        { id: 'acme::gone', effort: 'low', harness: 'iii' },
      ],
      LISTS,
      'iii',
    )
    expect(keys(rows)).toEqual([
      'favorite/acp-codex/acme::mini',
      'favorite/iii/acme::big',
    ])
    expect(rows[0].effort).toBe('high')
  })

  it('gives one without a harness to the chat’s, else to the first that has it', () => {
    const old = [{ id: 'acme::big', effort: 'default' }]
    expect(keys(favoriteRows(old, LISTS, 'acp-codex'))).toEqual([
      'favorite/acp-codex/acme::big',
    ])
    expect(
      keys(
        favoriteRows([{ id: 'acme::mini', effort: 'default' }], LISTS, 'iii'),
      ),
    ).toEqual(['favorite/acp-codex/acme::mini'])
    expect(isFavorite(old, 'iii', 'acme::big')).toBe(true)
  })

  it('lists a model once when it is there with and without a harness', () => {
    const twice = [
      { id: 'acme::big', effort: 'default' },
      { id: 'acme::big', effort: 'high', harness: 'iii' },
    ]
    expect(favoriteRows(twice, LISTS, 'iii')).toHaveLength(1)
  })
})

describe('one harness', () => {
  it('folds older models away at the end, but not the one in use', () => {
    const rows = harnessRows(III)
    expect(rows.at(-1)).toMatchObject({ kind: 'older', count: 1, open: false })
    expect(keys(rows)).not.toContain('list/iii/acme::old')
    expect(keys(harnessRows(III, { olderOpen: true })).at(-1)).toBe(
      'list/iii/acme::old',
    )
    const kept = harnessRows(III, { keep: (id) => id === 'acme::old' })
    expect(keys(kept)).toContain('list/iii/acme::old')
    expect(kept.some((row) => row.kind === 'older')).toBe(false)
  })

  it('offers a provider that needs setup only where it can be set up', () => {
    const setup = (configurable: boolean) =>
      harnessRows(III, { configurable }).filter((row) => row.kind === 'setup')
    expect(keys(setup(true))).toEqual(['setup/dune'])
    expect(setup(false)).toEqual([])
  })

  it('leads to the settings under the notice of a provider without a key', () => {
    const list = (configured: boolean) => ({
      ...III,
      options: [],
      providers: [
        provider('xai', {
          configured,
          discovery: { outcome: 'not_configured', stale: false },
        }),
      ],
    })
    const rows = (configured: boolean) =>
      keys(harnessRows(list(configured), { configurable: true }))
    expect(rows(false)).toEqual(['provider/xai', 'notice/xai', 'setup/xai'])
    expect(rows(true)).toEqual(['provider/xai', 'notice/xai'])
  })

  it('names two providers of what reads as one model', () => {
    const twins = {
      ...III,
      options: [
        model('anthropic::opus', 'Claude Opus 4.8'),
        model('claude-code::opus', 'Claude Opus 4.8 (Claude Code)'),
        model('acme::big', 'big 2'),
      ],
    }
    const rows = harnessRows(twins).filter((row) => row.kind === 'model')
    expect(rows.map((row) => fromTwoProviders(row, rows))).toEqual([
      false,
      true,
      true,
    ])
  })

  it('names no provider when an agent has only one', () => {
    expect(harnessRows(AGENT).every((row) => row.kind === 'model')).toBe(true)
  })
})

describe('search', () => {
  const find = (query: string, current = 'iii') =>
    keys(searchRows(query, LISTS, [], current))

  it('covers every harness, the chat’s first', () => {
    expect(find('big 2')).toEqual([
      'search/iii/acme::big',
      'search/acp-codex/acme::big',
    ])
    expect(find('big 2', 'acp-codex')[0]).toBe('search/acp-codex/acme::big')
  })

  it('leads to a provider that needs setting up, once, instead of its models', () => {
    const dune = {
      ...III,
      options: [
        ...III.options,
        model('dune::one', 'one'),
        model('dune::two', 'two'),
      ],
    }
    const find = (configurable: boolean) =>
      keys(searchRows('dune', [dune], [], 'iii', configurable))
    expect(find(true)).toEqual(['setup/dune'])
    expect(find(false)).toEqual([
      'search/iii/dune::one',
      'search/iii/dune::two',
    ])
  })

  it('finds a harness by its name, and older models', () => {
    expect(find('codex')).toEqual([
      'search/acp-codex/acme::big',
      'search/acp-codex/acme::mini',
    ])
    expect(find('big 1')).toEqual(['search/iii/acme::old'])
  })
})
