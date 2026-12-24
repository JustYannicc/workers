/**
 * The words on the rows of an agent's calls on a chat: "Read Fix login bug",
 * "Sent to Fix login bug". The title itself is not in most answers, so the
 * summary says "a chat" and links it; the row puts the live title there.
 *
 * session-manager has no page of its own, and only the console knows which
 * chat a row is in, so these are the console's. The harness's page may word
 * its own calls, and wins where it does.
 */

import {
  type ActionForms,
  actionTitle,
  type CallState,
  callState,
} from '@iii-dev/console-ui/row-words'
import { isStreamingArguments } from '@/components/chat/harness/parsers'
import { unwrapEnvelope } from '@/components/chat/sandbox/parsers'
import type { FunctionCallMessage } from '@/types/chat'
import type { FunctionCallRowSummary } from '@/types/injectable-ui'

type Fields = Record<string, unknown>

const fields = (value: unknown): Fields =>
  value && typeof value === 'object' && !Array.isArray(value)
    ? (value as Fields)
    : {}
const text = (value: unknown): string | undefined =>
  typeof value === 'string' && value.trim() ? value.trim() : undefined

const READ: ActionForms = ['read', 'reading', 'read']
const CHECK_ON: ActionForms = ['check on', 'checking on', 'checked on']
const SEND_TO: ActionForms = ['send to', 'sending to', 'sent to']
const STOP: ActionForms = ['stop', 'stopping', 'stopped']

const ACTIONS: Readonly<Record<string, ActionForms>> = {
  'session::get': READ,
  'session::messages': READ,
  'session::messages-tail': READ,
  'session::messages-range': READ,
  'harness::status': CHECK_ON,
  'harness::send': SEND_TO,
  'harness::stop': STOP,
}

const NAME_MAX = 100

export const isChatCall = (functionId: string): boolean =>
  Object.hasOwn(ACTIONS, functionId)

/** The call failed because there is no such chat, so there is none to open. */
function isMissingChat(output: unknown): boolean {
  const error = fields(output).error
  return /\bsession\/not_found\b/.test(
    typeof error === 'string' ? error : JSON.stringify(error ?? ''),
  )
}

/** The sentence, without "Stopped stopping". */
const titleOf = (state: CallState, forms: ActionForms, chat: string): string =>
  state === 'stopped' && forms === STOP
    ? `Interrupted while stopping ${chat}`
    : actionTitle(state, forms, chat)

export function chatRowSummary(
  message: FunctionCallMessage,
): FunctionCallRowSummary | null {
  if (!isChatCall(message.functionId)) return null
  const forms = ACTIONS[message.functionId] as ActionForms
  const state = callState(message)
  const input = fields(unwrapEnvelope(message.input))
  // An unloaded row's output only stands in for the one the page left out: its
  // `null` is no answer.
  const answer =
    state === 'done' && !message.unloaded
      ? unwrapEnvelope(message.output)
      : undefined
  // An id that is still being written is the start of one, and no id at all
  // may still come.
  const writing = isStreamingArguments(message.input)
  const asked = writing ? undefined : text(input.session_id)
  const isNew = message.functionId === 'harness::send' && !writing && !asked
  if (!asked && !isNew && !writing) return null

  if (
    asked &&
    asked === message.sessionId &&
    !message.fromOtherChat &&
    !message.calledNamespace
  )
    return { title: titleOf(state, forms, 'this chat') }
  // `harness::status` answers `null` too, for a chat without a turn.
  if (message.functionId === 'session::get' && answer === null)
    return { title: 'Found no chat to read' }
  if (
    message.functionId === 'harness::stop' &&
    fields(answer).stopping === false
  )
    return {
      title: 'Found nothing to stop in a chat',
      link: { text: 'a chat', to: { session: asked as string } },
    }

  // A chat the send creates has its id in the answer only.
  const session = asked ?? text(fields(answer).session_id)
  // The row clips a long title, and a clipped link is none: cut it before.
  const given = isNew
    ? text(fields(input.session).title)?.slice(0, NAME_MAX).trim()
    : undefined
  // The agent picks that title, and it may be the one of a chat that exists:
  // until there is an id, the sentence says that the chat is a new one.
  const newChat = given ? `a new chat called “${given}”` : 'a new chat'
  const name = isNew && !session ? newChat : (given ?? 'a chat')
  return {
    title: titleOf(state, forms, name),
    ...(session && !(state === 'failed' && isMissingChat(message.output))
      ? { link: { text: name, to: { session } } }
      : {}),
  }
}
