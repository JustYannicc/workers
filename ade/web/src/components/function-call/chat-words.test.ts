import { describe, expect, it } from 'vitest'
import { transcriptToMessages } from '@/lib/sessions/entry-mapper'
import type { TranscriptItem } from '@/lib/sessions/types'
import type { FunctionCallMessage } from '@/types/chat'
import { chatRowSummary, isChatCall } from './chat-words'
import { FIRST_PARTY_RENDERERS, rowSummaryOf } from './renderer-registry'
import { unreadOutput } from './row-summary'

const ok = (details: unknown) => ({ content: [], details })
const error = (details: unknown, message = 'no') => ({
  error: { kind: 'function_error', message, details },
})
const chat = (session: string, text = 'a chat') => ({ text, to: { session } })

const words = (
  functionId: string,
  input: unknown,
  output: unknown = ok({}),
  extra: Partial<FunctionCallMessage> = {},
) =>
  chatRowSummary({
    id: 'm',
    role: 'function-call',
    functionId,
    input,
    output,
    sessionId: 'here',
    createdAt: 0,
    ...extra,
  })

describe('a call on another chat', () => {
  it.each([
    ['session::get', { meta: {} }, 'Read a chat'],
    ['session::messages', { messages: [] }, 'Read a chat'],
    ['session::messages-tail', { messages: [] }, 'Read a chat'],
    ['session::messages-range', { messages: [] }, 'Read a chat'],
    ['harness::status', { status: 'running' }, 'Checked on a chat'],
    ['harness::send', { session_id: 's', accepted: true }, 'Sent to a chat'],
    ['harness::stop', { stopping: true }, 'Stopped a chat'],
  ])('%s names it', (id, details, title) => {
    expect(words(id, { session_id: 's' }, ok(details))).toEqual({
      title,
      link: chat('s'),
    })
  })

  it.each([
    ['running', undefined, { running: true }, 'Sending to a chat'],
    ['waiting', undefined, { pendingApproval: true }, 'Send to a chat'],
    ['failed', error({}), {}, 'Failed to send to a chat'],
    [
      'declined',
      error({ status: 'denied', denied_by: 'user' }),
      {},
      'Declined to send to a chat',
    ],
    [
      'stopped',
      error({ error: 'interrupted' }),
      {},
      'Stopped sending to a chat',
    ],
    ['unread', error({ unread: true }), {}, 'Send to a chat'],
    ['unanswered', undefined, {}, 'Send to a chat'],
  ])('reads right when %s', (_, output, extra, title) => {
    expect(
      chatRowSummary({
        id: 'm',
        role: 'function-call',
        functionId: 'harness::send',
        input: { session_id: 's', message: 'Go on' },
        sessionId: 'here',
        createdAt: 0,
        ...(output === undefined ? {} : { output }),
        ...extra,
      }),
    ).toEqual({ title, link: chat('s') })
  })

  it('says "this chat" for its own, with nothing to open', () => {
    expect(words('harness::send', { session_id: 'here' })).toEqual({
      title: 'Sent to this chat',
    })
    expect(words('session::messages', { session_id: 'here' })).toEqual({
      title: 'Read this chat',
    })
  })

  it('never says "this chat" for a call of another chat or machine', () => {
    const held = { pendingApproval: true, output: undefined }
    const own = { session_id: 'here' }
    expect(
      words('harness::stop', own, undefined, { ...held, fromOtherChat: true }),
    ).toEqual({ title: 'Stop a chat', link: chat('here') })
    expect(
      words('harness::stop', own, undefined, {
        ...held,
        calledNamespace: 'laptop',
      })?.title,
    ).toBe('Stop a chat')
  })

  it('has its own words for a stop that was cut off', () => {
    const cut = error({ error: 'interrupted' })
    expect(words('harness::stop', { session_id: 's' }, cut)).toEqual({
      title: 'Interrupted while stopping a chat',
      link: chat('s'),
    })
    expect(words('harness::stop', { session_id: 'here' }, cut)?.title).toBe(
      'Interrupted while stopping this chat',
    )
  })

  it('names a chat the send creates once the answer has it', () => {
    const input = { message: 'Go', session: { title: 'Fix login bug' } }
    const running = { running: true, output: undefined }
    expect(words('harness::send', input, undefined, running)).toEqual({
      title: 'Sending to a new chat called “Fix login bug”',
    })
    expect(words('harness::send', input, ok({ session_id: 'n' }))).toEqual({
      title: 'Sent to Fix login bug',
      link: chat('n', 'Fix login bug'),
    })
    expect(
      words('harness::send', { message: 'Go' }, undefined, running),
    ).toEqual({ title: 'Sending to a new chat' })
    expect(
      words('harness::send', { message: 'Go' }, ok({ session_id: 'n' })),
    ).toEqual({ title: 'Sent to a chat', link: chat('n') })
  })

  it.each([
    ['waiting', undefined, { pendingApproval: true }, 'Send to'],
    ['running', undefined, { running: true }, 'Sending to'],
    ['failed', error({}), {}, 'Failed to send to'],
    [
      'declined',
      error({ status: 'denied', denied_by: 'user' }),
      {},
      'Declined to send to',
    ],
    ['stopped', error({ error: 'interrupted' }), {}, 'Stopped sending to'],
    ['unread', error({ unread: true }), {}, 'Send to'],
    ['unanswered', undefined, {}, 'Send to'],
    ['done but not loaded', unreadOutput(false), { unloaded: true }, 'Sent to'],
  ])(
    'never passes a new chat off as an existing one: %s',
    (_, output, extra, verb) => {
      const summary = chatRowSummary({
        id: 'm',
        role: 'function-call',
        functionId: 'harness::send',
        input: { message: 'Go', session: { title: 'Ship the release' } },
        sessionId: 'here',
        createdAt: 0,
        ...(output === undefined ? {} : { output }),
        ...extra,
      })
      expect(summary).toEqual({
        title: `${verb} a new chat called “Ship the release”`,
      })
    },
  )

  it.each([
    ['session::get', 'Read a chat'],
    ['session::messages', 'Read a chat'],
    ['harness::status', 'Checked on a chat'],
    ['harness::send', 'Sent to a chat'],
    ['harness::stop', 'Stopped a chat'],
  ])('takes a result that is not loaded for no answer: %s', (id, title) => {
    expect(
      words(id, { session_id: 's' }, unreadOutput(false), { unloaded: true }),
    ).toEqual({ title, link: chat('s') })
  })

  it('keeps the link of a new chat with a very long title', () => {
    const summary = rowSummaryOf(FIRST_PARTY_RENDERERS, {
      id: 'm',
      role: 'function-call',
      functionId: 'harness::send',
      input: { message: 'Go', session: { title: 'Plan '.repeat(60) } },
      output: ok({ session_id: 'n' }),
      createdAt: 0,
    })
    expect(summary?.link?.to).toEqual({ session: 'n' })
  })

  it('claims no more than the answer', () => {
    expect(words('session::get', { session_id: 's' }, ok(null))).toEqual({
      title: 'Found no chat to read',
    })
    // It may be there, without a turn.
    expect(words('harness::status', { session_id: 's' }, ok(null))).toEqual({
      title: 'Checked on a chat',
      link: chat('s'),
    })
    expect(
      words('harness::stop', { session_id: 's' }, ok({ stopping: false })),
    ).toEqual({ title: 'Found nothing to stop in a chat', link: chat('s') })
    // There is no such chat: not one that was deleted, and none to open.
    expect(
      words(
        'session::messages',
        { session_id: 's' },
        error({}, 'session/not_found: session s does not exist'),
      ),
    ).toEqual({ title: 'Failed to read a chat' })
  })

  it('waits for the whole id while the call is written', () => {
    const writing = (functionId: string) =>
      words(
        functionId,
        { session_id: 's_lo', _streaming: '{"sess' },
        undefined,
        {
          running: true,
          output: undefined,
        },
      )
    expect(writing('session::messages')).toEqual({ title: 'Reading a chat' })
    expect(writing('harness::send')).toEqual({ title: 'Sending to a chat' })
  })

  it('leaves everything else alone', () => {
    expect(words('session::messages', {})).toBeNull()
    expect(words('session::messages', undefined)).toBeNull()
    expect(words('session::list', { session_id: 's' })).toBeNull()
    for (const id of ['harness::spawn', 'session::search', 'toString'])
      expect(isChatCall(id)).toBe(false)
  })
})

describe('from the transcript', () => {
  const call = (function_id: string, args: unknown): TranscriptItem => ({
    entry_id: 'e_1',
    message: {
      role: 'assistant',
      content: [
        { type: 'function_call', id: 'c', function_id, arguments: args },
      ],
      stop_reason: 'function_call',
      model: 'm',
      provider: 'p',
      timestamp: 1,
    },
  })
  const result: TranscriptItem = {
    entry_id: 'e_2',
    message: {
      role: 'function_result',
      function_call_id: 'c',
      function_id: 'session::messages',
      content: [],
      details: { messages: [] },
      is_error: false,
      timestamp: 2,
    },
  }

  it.each([
    ['unwrapped', call('session::messages', { session_id: 's' })],
    [
      'through agent_call',
      call('agent_call', {
        function: 'session::messages',
        description: 'Look at the other chat',
        payload: { session_id: 's' },
      }),
    ],
  ])('works %s', (_, item) => {
    const [row] = transcriptToMessages([item, result], 'here')
    expect(
      rowSummaryOf(FIRST_PARTY_RENDERERS, row as FunctionCallMessage),
    ).toEqual({
      title: 'Read a chat',
      link: chat('s'),
    })
  })
})
