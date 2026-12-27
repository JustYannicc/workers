import { describe, expect, it } from 'vitest'
import type { AssistantMessage, Message } from '@/types/chat'
import { earlierAnswer } from './earlier-answer'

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
const long = (length: number) => say('answer', 'x'.repeat(length))
const watch = call('github::pr::watch')

describe('earlierAnswer', () => {
  /** What is found above closing words, after a call. */
  const found = (...between: Message[]) =>
    earlierAnswer([call(), ...between], between.length + 1)?.id ?? null

  it.each<[string, Message[]]>([
    ['300 characters and one call', [long(300), call()]],
    ['600 characters and two calls', [long(600), call(), call()]],
    ['1000 characters and many calls', [long(1000), ...Array(9).fill(call())]],
    [
      'a table and two calls',
      [say('answer', '| a | b |\n| - | - |\n| 1 | 2 |'), call(), call()],
    ],
    [
      'code and two calls',
      [say('answer', 'So:\n```ts\nrun()\n```'), call(), call()],
    ],
    ['calls that only tidy up', [long(200), ...Array(6).fill(watch)]],
    ['short notes after it', [long(200), watch, say('It is on.'), watch]],
  ])('finds an answer above %s', (_, between) => {
    expect(found(...between)).toBe('answer')
  })

  it.each<[string, Message[]]>([
    ['200 characters and two calls', [long(200), call(), call()]],
    ['a short note', [say('Looking around.'), call()]],
    [
      'a long progress note',
      [
        say('note', `I'm checking which are fixed. ${'x '.repeat(300)}`),
        call(),
      ],
    ],
  ])('finds none above %s', (_, between) => {
    expect(found(...between)).toBeNull()
  })

  it('takes "Let me be clear" for an answer', () => {
    const clear = say('answer', `Let me be clear: ${'x '.repeat(100)}`)
    expect(found(clear, call())).toBe('answer')
  })

  it('takes the last one', () => {
    expect(found(say('first', 'x'.repeat(500)), call(), long(500))).toBe(
      'answer',
    )
  })
})
