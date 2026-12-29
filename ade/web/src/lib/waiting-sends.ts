/**
 * Messages whose Send was pressed while the connection was gone. They go out by
 * themselves once it is back: each once, in their order, and changed until then as the
 * person likes. Only in the page they were written in: after a reload they are back in the
 * message box (`outbox`), and the person sends them.
 *
 * A chat in which a person has written since is another conversation than the one the
 * message was meant for, so there it stays, says why, and waits for the person.
 */

import { useSyncExternalStore } from 'react'
import { chatWentOn } from '@/lib/chat-went-on'
import { isConnectionGone, onEngineReturned } from '@/lib/engine-return'
import type { Attachment } from '@/types/chat'

export interface WaitingContent {
  text: string
  attachments: Attachment[]
}

/** Why it does not go by itself: somebody wrote in the chat, nobody can tell, the one
 *  before it is back in the message box, or the person left while they were changing it. */
export type StaysBecause = 'wentOn' | 'unknown' | 'behind' | 'edited'

/** The harness has it, it is back in the message box, or it never left this page. */
export type SendOutcome = 'sent' | 'back' | 'notConnected'

export interface WaitingSend extends WaitingContent {
  id: string
  /** It waits for the person, not for the connection. */
  stays?: StaysBecause
  /** It is open in the message box. */
  editing?: boolean
  /** It is on its way: nothing about it can be changed any more. */
  going?: boolean
}

export interface NewWaitingSend extends WaitingContent {
  id: string
  conversationId: string
  /** The last entry of the chat this page showed. */
  seen: string | null
  /** What else it showed: no news on return. */
  known: Iterable<string>
  /** The chat has no session yet, so nobody else can have written there. */
  newChat: boolean
  /** Its turn has come. `follows`: one that waited before it went out already. Resolves
   *  once it is clear what became of it, not when the reply is there. */
  send: (content: WaitingContent, follows: boolean) => Promise<SendOutcome>
  /** Its words or files are others now. */
  onChange?: (content: WaitingContent) => void
  onRemove?: () => void
}

interface Entry {
  row: WaitingSend
  message: NewWaitingSend
  /** The person said it goes, whatever became of the chat. */
  anyway: boolean
}

interface Chat {
  entries: Entry[]
  /** Those that went out: no news for the ones behind them. */
  sent: Set<string>
  running: boolean
}

const chats = new Map<string, Chat>()
const listeners = new Set<() => void>()
const rowsOf = new Map<string, readonly WaitingSend[]>()
const NONE: readonly WaitingSend[] = []

function changed(conversationId: string): void {
  const entries = chats.get(conversationId)?.entries ?? []
  if (entries.length > 0)
    rowsOf.set(
      conversationId,
      entries.map(({ row }) => row),
    )
  else rowsOf.delete(conversationId)
  for (const listener of [...listeners]) listener()
}

export const waitingSends = (conversationId: string): readonly WaitingSend[] =>
  rowsOf.get(conversationId) ?? NONE

export function useWaitingSends(
  conversationId: string,
): readonly WaitingSend[] {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => waitingSends(conversationId),
    () => NONE,
  )
}

function find(conversationId: string, id: string): Entry | undefined {
  return chats
    .get(conversationId)
    ?.entries.find((entry) => entry.row.id === id && !entry.row.going)
}

function patch(
  conversationId: string,
  entry: Entry,
  next: Partial<WaitingSend>,
): void {
  entry.row = { ...entry.row, ...next }
  changed(conversationId)
}

function drop(conversationId: string, entry: Entry): void {
  const chat = chats.get(conversationId)
  if (!chat) return
  chat.entries = chat.entries.filter((other) => other !== entry)
  if (chat.entries.length === 0) chats.delete(conversationId)
  changed(conversationId)
}

/** Puts the message behind those that wait in its chat already. */
export function waitForConnection(message: NewWaitingSend): void {
  const { id, conversationId, text, attachments } = message
  const chat = chats.get(conversationId) ?? {
    entries: [],
    sent: new Set<string>(),
    running: false,
  }
  chats.set(conversationId, chat)
  chat.entries = [
    ...chat.entries,
    { row: { id, text, attachments }, message, anyway: false },
  ]
  changed(conversationId)
  // It came back in the very moment of the send.
  if (!isConnectionGone()) void run(conversationId)
}

/** Sends what waits in the chat, one after the other, up to one that has to stay. */
async function run(conversationId: string): Promise<void> {
  const chat = chats.get(conversationId)
  if (!chat || chat.running) return
  chat.running = true
  try {
    for (;;) {
      const entry = chat.entries[0]
      if (!entry || isConnectionGone()) return
      const { row, message, anyway } = entry
      if (row.editing || (row.stays && !anyway)) return
      const isFirstOfNew = message.newChat && chat.sent.size === 0
      if (!anyway && !isFirstOfNew) {
        const known = new Set([...message.known, ...chat.sent])
        const answer = await chatWentOn(conversationId, message.seen, known)
        // Changed, sent on or taken out meanwhile, or the connection went again.
        if (chat.entries[0] !== entry || isConnectionGone()) continue
        if (entry.row.editing || entry.anyway) continue
        if (answer !== 'no') {
          patch(conversationId, entry, {
            stays: answer === 'yes' ? 'wentOn' : 'unknown',
          })
          return
        }
      }
      patch(conversationId, entry, { going: true, stays: undefined })
      const { text, attachments } = entry.row
      const outcome = await message
        .send({ text, attachments }, chat.sent.size > 0)
        .catch(() => 'back' as const)
      if (outcome === 'notConnected') {
        // On return it goes; where nobody says that it is back, the person does.
        const stays = isConnectionGone() ? undefined : ('unknown' as const)
        patch(conversationId, entry, { going: false, stays })
        return
      }
      if (outcome === 'sent') chat.sent.add(message.id)
      drop(conversationId, entry)
      if (outcome === 'sent') continue
      // What was written after it must not overtake it.
      const next = chat.entries[0]
      if (next) patch(conversationId, next, { stays: 'behind' })
      return
    }
  } finally {
    chat.running = false
  }
}

onEngineReturned(() => {
  for (const [conversationId, { entries }] of [...chats]) {
    const first = entries[0]
    // Nobody could tell last time.
    if (first?.row.stays === 'unknown')
      patch(conversationId, first, { stays: undefined })
    void run(conversationId)
  }
})

/** What the message box makes of it so far: only a reload brings that back. */
export function noteWaitingEdit(
  conversationId: string,
  id: string,
  content: WaitingContent,
): void {
  const entry = find(conversationId, id)
  if (entry?.row.editing) entry.message.onChange?.(content)
}

/** Opens it in the message box, or closes it unchanged. False when it is gone. */
export function editWaitingSend(
  conversationId: string,
  id: string,
  editing: boolean,
): boolean {
  const entry = find(conversationId, id)
  if (!entry) return false
  const { text, attachments } = entry.row
  if (entry.row.editing && !editing)
    entry.message.onChange?.({ text, attachments })
  patch(conversationId, entry, { editing })
  if (!editing) void run(conversationId)
  return true
}

/** In place. `leaves`: the person left while they were changing it, so it does not go out
 *  before they say so. False when it is on its way already. */
export function changeWaitingSend(
  conversationId: string,
  id: string,
  { text, attachments }: WaitingContent,
  leaves = false,
): boolean {
  const entry = find(conversationId, id)
  if (!entry) return false
  patch(conversationId, entry, {
    text,
    attachments,
    editing: false,
    ...(leaves ? { stays: 'edited' as const } : {}),
  })
  entry.message.onChange?.({ text, attachments })
  if (!leaves) void run(conversationId)
  return true
}

/** False when it is on its way already. */
export function removeWaitingSend(conversationId: string, id: string): boolean {
  const entry = find(conversationId, id)
  if (!entry) return false
  drop(conversationId, entry)
  entry.message.onRemove?.()
  void run(conversationId)
  return true
}

/** The person has seen why it stays, and sends it all the same. */
export function sendWaitingAnyway(conversationId: string, id: string): void {
  const entry = find(conversationId, id)
  const chat = chats.get(conversationId)
  if (!entry || !chat || isConnectionGone()) return
  entry.anyway = true
  // It is the one they chose, so it goes before those that stay.
  chat.entries = [entry, ...chat.entries.filter((other) => other !== entry)]
  patch(conversationId, entry, { stays: undefined, editing: false })
  void run(conversationId)
}

/** The chat is deleted. */
export function forgetWaitingSends(conversationId: string): void {
  for (const { id } of waitingSends(conversationId))
    removeWaitingSend(conversationId, id)
}

export function resetWaitingSendsForTests(): void {
  chats.clear()
  rowsOf.clear()
}
