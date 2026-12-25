import { describe, expect, it } from 'vitest'
import {
  handoverChoiceFields,
  parsePendingHandover,
  pendingHandoverOf,
} from './pending-handover'

const stored = {
  harness: 'acp-opencode',
  name: 'OpenCode',
  model: 'opencode::big-pickle',
  thinking_level: 'high',
  speed: 'fast',
  model_options: [{ id: 'thinking', value: true }, { id: 3 }],
  anyway: true,
  picked_at: 1,
}

describe('the agent picked for the next message', () => {
  it('is read from the chat with all that was picked for it', () => {
    const pick = parsePendingHandover(stored)
    expect(pick).toEqual({
      harness: 'acp-opencode',
      name: 'OpenCode',
      model: 'opencode::big-pickle',
      thinkingLevel: 'high',
      speed: 'fast',
      modelOptions: [{ id: 'thinking', value: true }],
      anyway: true,
    })
    // And goes back under the same names.
    expect(pick && handoverChoiceFields(pick)).toEqual({
      model: 'opencode::big-pickle',
      thinking_level: 'high',
      speed: 'fast',
      model_options: [{ id: 'thinking', value: true }],
      anyway: true,
    })
  })

  it('has the new agent’s defaults where nothing was picked', () => {
    const pick = parsePendingHandover({ harness: 'acp-opencode' })
    expect(pick).toEqual({
      harness: 'acp-opencode',
      model: null,
      thinkingLevel: 'default',
      speed: 'standard',
    })
    expect(pick && handoverChoiceFields(pick)).toEqual({})
  })

  it('is none when it can’t be read, or names the agent that has the chat', () => {
    for (const value of [undefined, null, 'acp-opencode', {}, { harness: ' ' }])
      expect(parsePendingHandover(value)).toBeNull()
    const sessionMetadata = { pending_handover: stored }
    const of = (harness?: string) =>
      pendingHandoverOf({ harness, sessionMetadata })?.harness
    expect(of('acp-codex')).toBe('acp-opencode')
    expect(of()).toBe('acp-opencode')
    expect(of('acp-opencode')).toBeUndefined()
    expect(pendingHandoverOf({ harness: 'acp-codex' })).toBeNull()
  })
})
