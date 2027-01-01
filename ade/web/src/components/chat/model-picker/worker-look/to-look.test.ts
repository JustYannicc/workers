import { describe, expect, it } from 'vitest'
import type { ProviderOptionDescriptor } from '../lib/types'
import { optionKind, shortId } from './to-look'

const select = (
  id: string,
  role?: 'reasoning' | 'mode',
): ProviderOptionDescriptor => ({
  id,
  label: id,
  type: 'select',
  options: [],
  role,
})

describe('the options a worker’s look may draw', () => {
  it('knows levels, thinking, context and speed', () => {
    expect(optionKind(select('effort'))).toBe('level')
    expect(optionKind(select('an-agents-own', 'reasoning'))).toBe('level')
    expect(optionKind(select('thinking'))).toBe('thinking')
    expect(optionKind(select('contextWindow'))).toBe('context')
    expect(optionKind(select('serviceTier'))).toBe('speed')
    expect(optionKind(select('fastMode'))).toBe('speed')
  })

  it('leaves out every other one, also one nobody has heard of', () => {
    for (const id of ['sandbox', 'network', 'agent', 'ultracode', 'brand-new'])
      expect(optionKind(select(id))).toBeNull()
    expect(optionKind(select('effort', 'mode'))).toBeNull()
  })
})

it('names a row without the id of its model, and always the same', () => {
  const id = shortId('claude::secret')
  expect(id).not.toContain('secret')
  expect(shortId('claude::secret')).toBe(id)
  expect(shortId('claude::other')).not.toBe(id)
})
