import { describe, expect, it } from 'vitest'
import type { AssistantMessage, Message } from '@/types/chat'
import { answerBefore } from './answer-before'

const say = (id: string, content = id): AssistantMessage => ({
  id,
  role: 'assistant',
  content,
  stopReason: 'function_call',
  createdAt: 0,
})
const call = (functionId = 'garden::water'): Message => ({
  id: functionId,
  role: 'function-call',
  functionId,
  input: {},
  output: {},
  createdAt: 0,
})
const thought: Message = {
  id: 'think',
  role: 'thought',
  content: 'think',
  durationMs: 1,
  createdAt: 0,
}

describe('an answer before a short sign-off', () => {
  const words = 'Closed the three that were fixed, each with its reason. '
  const answer = say('answer', words.repeat(4))
  const long = say('answer', words.repeat(8))
  const watch = call('github::pr::watch')
  const last = say('last', 'Watching #12.')
  const found = (between: Message[], closing = last) =>
    answerBefore(
      [call(), ...between, closing],
      closing,
      new Set(['harness::ask']),
    )?.id ?? null

  it('is found across calls that only tidy up', () => {
    expect(found([answer, watch])).toBe('answer')
    expect(found([answer, thought, watch])).toBe('answer')
    expect(found([answer, watch, say('It is on.'), watch])).toBe('answer')
    expect(found([answer, watch, watch, watch, watch])).toBe('answer')
    expect(found([answer, watch, watch, watch, watch, watch])).toBeNull()
  })

  it('is found across one call that does something when it is long', () => {
    expect(found([long, call()])).toBe('answer')
    expect(found([long, call(), watch])).toBe('answer')
    expect(found([answer, call()])).toBeNull()
    expect(found([long, call(), call()])).toBeNull()
  })

  it('is no progress note, and none before a reply that says it itself', () => {
    const note = `I'm checking which of them are fixed. ${words.repeat(4)}`
    expect(found([say('answer', note), watch])).toBeNull()
    const list = say('last', 'Two are left:\n\n- one\n- two')
    expect(found([answer, watch], list)).toBeNull()
  })

  it('is not looked for above a question', () => {
    expect(found([long, watch, call('harness::ask')])).toBeNull()
  })
})
