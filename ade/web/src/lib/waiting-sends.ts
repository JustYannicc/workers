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
import {
  isConnectionGone,
  onEngineReturned,
  watchConnectionGone,
} from '@/lib/engine-return'
import type { Attachment } from '@/types/chat'

export interface WaitingContent {
  text: string
  attachments: Attachment[]
}

/** Why it does not go by itself: somebody wrote in the chat, nobody can tell, the one
 *  before it is back in the message box, the person pressed Stop, or they left while they
 *  were changing it. */
export type StaysBecause =
  | 'wentOn'
  | 'unknown'
  | 'behind'
  | 'stopped'
  | 'edited'

/** The harness has it, it is back in the message box, or it never left this page: for want
 *  of a connection, or because the person pressed Stop first. */
export type SendOutcome = 'sent' | 'back' | 'notConnected' | 'stopped'

/** Why one on its way must not go out any more: a Stop, or another break, after which the
 *  engine can be another one and the chat has to be looked at again. */
export type Cut = 'stopped' | 'broke'

export interface WaitingSend extends WaitingContent {
  id: string
  /** It waits for the person, not for the connection. */
  stays?: StaysBecause
  /** It is open in the message box. */
  editing?: boolean
  /** It is on its way: nothing about it can be changed any more. */
  going?: boolean
  /** One sent before it is still on its way. */
  waitsForOther?: boolean
}

export interface NewWaitingSend extends WaitingContent {
  id: string
  conversationId: string
  /** Its place among all that was sent from this page (`sendStarts`). */
  place: number
  /** The last entry of the chat this page showed. */
  seen: string | null
  /** What else it showed: no news on return. */
  known: Iterable<string>
  /** The chat has no session yet, so nobody else can have written there. Read each time:
   *  a try that failed can have made it. */
  readonly newChat: boolean
  /** Its turn has come. `follows`: one that waited before it went out already. `cut` is to
   *  be asked right before it leaves. Resolves once it is clear what became of it, not when
   *  the reply is there. */
  send: (
    content: WaitingContent,
    follows: boolean,
    cut: () => Cut | null,
  ) => Promise<SendOutcome>
  /** Its words or files are others now. */
  onChange?: (content: WaitingContent) => void
  onRemove?: () => void
}

interface Entry {
  row: WaitingSend
  message: NewWaitingSend
  /** The person said it goes, whatever became of the chat. */
  anyway: boolean
  /** They pressed Stop while it was on its way. */
  stopped?: boolean
}

interface Chat {
  /** In the order they were sent in. */
  entries: Entry[]
  /** The places of those that went out without waiting and aren't settled. */
  out: Set<number>
  /** Those that went out: no news for the ones behind them. */
  sent: Set<string>
  running: boolean
}

const chats = new Map<string, Chat>()
const listeners = new Set<() => void>()
const rowsOf = new Map<string, readonly WaitingSend[]>()
const NONE: readonly WaitingSend[] = []
let waitingChats: ReadonlySet<string> = new Set()

/** False from a break until the same engine is certain to be back: a page that reloads
 *  instead, because the engine was started anew, sends nothing by itself. */
let isBack = true
/** How often it came back: an answer from before the last time says nothing. */
let returns = 0
/** How often it went. Not each time is it said to be back. */
let breaks = 0

function chatOf(conversationId: string): Chat {
  const chat = chats.get(conversationId) ?? {
    entries: [],
    out: new Set<number>(),
    sent: new Set<string>(),
    running: false,
  }
  chats.set(conversationId, chat)
  return chat
}

function forgetEmpty(conversationId: string): void {
  const chat = chats.get(conversationId)
  if (chat && chat.entries.length === 0 && chat.out.size === 0)
    chats.delete(conversationId)
}

function changed(conversationId: string): void {
  const entries = chats.get(conversationId)?.entries ?? []
  if (entries.length > 0)
    rowsOf.set(
      conversationId,
      entries.map(({ row }) => row),
    )
  else rowsOf.delete(conversationId)
  if (rowsOf.size !== waitingChats.size) waitingChats = new Set(rowsOf.keys())
  for (const listener of [...listeners]) listener()
}

export const waitingSends = (conversationId: string): readonly WaitingSend[] =>
  rowsOf.get(conversationId) ?? NONE

const watch = (listener: () => void) => {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

/** The chats in which something waits. */
export const useWaitingChats = (): ReadonlySet<string> =>
  useSyncExternalStore(
    watch,
    () => waitingChats,
    () => waitingChats,
  )

export function useWaitingSends(
  conversationId: string,
): readonly WaitingSend[] {
  return useSyncExternalStore(
    watch,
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
  // What the person said of it before counts no more.
  if (next.stays) entry.anyway = false
  changed(conversationId)
}

function drop(conversationId: string, entry: Entry): void {
  const chat = chats.get(conversationId)
  if (!chat) return
  chat.entries = chat.entries.filter((other) => other !== entry)
  forgetEmpty(conversationId)
  changed(conversationId)
}

let places = 0

/**
 * A message is sent. What waits behind it in the chat goes only once `settled` says what
 * became of it, and not by itself when it is back in the message box.
 */
export function sendStarts(
  conversationId: string,
  id: string,
): {
  place: number
  settled: (outcome: SendOutcome) => void
} {
  places += 1
  const place = places
  chatOf(conversationId).out.add(place)
  return {
    place,
    settled: (outcome) => {
      const chat = chats.get(conversationId)
      if (!chat?.out.delete(place)) return
      const next = chat.entries.find(({ message }) => message.place > place)
      // No news for the ones behind it, which may not have seen it in the chat.
      if (outcome === 'sent' && next) chat.sent.add(id)
      if (outcome === 'back' && next && !next.row.going && !next.row.stays)
        patch(conversationId, next, { stays: 'behind' })
      forgetEmpty(conversationId)
      void run(conversationId)
    },
  }
}

/** Whether what is sent in the chat now has to go behind one that is about to go out. */
export function goesBehindWaiting(conversationId: string): boolean {
  const first = waitingSends(conversationId)[0]
  return first !== undefined && !first.stays && !first.editing
}

/** Puts the message among those that wait in its chat already, in the order of their sends. */
export function waitForConnection(message: NewWaitingSend): void {
  const { id, conversationId, text, attachments, place } = message
  const chat = chatOf(conversationId)
  const entry = { row: { id, text, attachments }, message, anyway: false }
  const behind = chat.entries.findIndex(
    (other) => !other.row.going && other.message.place > place,
  )
  const at = behind < 0 ? chat.entries.length : behind
  chat.entries = [
    ...chat.entries.slice(0, at),
    entry,
    ...chat.entries.slice(at),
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
      if (!isBack && !anyway) {
        patch(conversationId, entry, { stays: 'unknown' })
        return
      }
      const waitsForOther =
        !anyway && [...chat.out].some((place) => place < message.place)
      if (waitsForOther !== Boolean(row.waitsForOther))
        patch(conversationId, entry, { waitsForOther })
      if (waitsForOther) return
      const isFirstOfNew = message.newChat && chat.sent.size === 0
      if (!anyway && !isFirstOfNew) {
        const before = breaks
        const known = new Set([...message.known, ...chat.sent])
        const answer = await chatWentOn(conversationId, message.seen, known)
        // Changed, sent on or taken out meanwhile, or the connection went again.
        if (chat.entries[0] !== entry || isConnectionGone()) continue
        if (entry.row.editing || entry.row.stays || entry.anyway) continue
        if (breaks !== before) continue
        if (answer !== 'no') {
          patch(conversationId, entry, {
            stays: answer === 'yes' ? 'wentOn' : 'unknown',
          })
          return
        }
      }
      patch(conversationId, entry, { going: true, stays: undefined })
      const { text, attachments } = entry.row
      const before = returns
      const breaksBefore = breaks
      entry.stopped = false
      const cut = () => {
        if (entry.stopped) return 'stopped'
        return breaks === breaksBefore ? null : 'broke'
      }
      const outcome = await message
        .send({ text, attachments }, chat.sent.size > 0, cut)
        .catch(() => 'back' as const)
      if (
        outcome === 'stopped' ||
        (outcome === 'notConnected' && entry.stopped)
      ) {
        patch(conversationId, entry, { going: false, stays: 'stopped' })
        return
      }
      if (outcome === 'notConnected') {
        // On return it goes; where nobody says that it is back, the person does. What they
        // said of the chat holds for the moment they said it.
        entry.anyway = false
        const goesAgain = isConnectionGone() || returns !== before
        patch(conversationId, entry, {
          going: false,
          stays: goesAgain ? undefined : 'unknown',
        })
        if (goesAgain) continue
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

watchConnectionGone(() => {
  if (isConnectionGone()) {
    isBack = false
    breaks += 1
    for (const { entries } of chats.values())
      for (const entry of entries) entry.anyway = false
    return
  }
  // Said in the same moment where the page stays (`onEngineReturned`). Else it reloads, or
  // the person kept it from that.
  setTimeout(() => {
    if (isBack || isConnectionGone()) return
    for (const [conversationId, { entries }] of [...chats]) {
      const first = entries[0]
      if (first && !first.row.going && !first.row.stays)
        patch(conversationId, first, { stays: 'unknown' })
    }
  }, 0)
})

onEngineReturned(() => {
  isBack = true
  returns += 1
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
  // Finished now, one that they left half-changed goes on.
  const stays = entry.row.stays === 'edited' ? undefined : entry.row.stays
  patch(conversationId, entry, {
    text,
    attachments,
    editing: false,
    stays: leaves ? 'edited' : stays,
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
  if (!entry || !chat || entry.row.editing || isConnectionGone()) return
  // It is the one they chose, so it goes before those that stay.
  const others = chat.entries.filter((other) => other !== entry)
  const going = others.filter(({ row }) => row.going)
  chat.entries = [...going, entry, ...others.filter(({ row }) => !row.going)]
  patch(conversationId, entry, { stays: undefined, waitsForOther: false })
  entry.anyway = true
  void run(conversationId)
}

/** The person pressed Stop: what waits starts no new turn by itself. */
export function stopWaitingSends(conversationId: string): void {
  for (const entry of chats.get(conversationId)?.entries ?? []) {
    if (entry.row.going) entry.stopped = true
    else patch(conversationId, entry, { stays: entry.row.stays ?? 'stopped' })
  }
}

/** The chat is deleted. */
export function forgetWaitingSends(conversationId: string): void {
  for (const { id } of waitingSends(conversationId))
    removeWaitingSend(conversationId, id)
}

export function resetWaitingSendsForTests(): void {
  chats.clear()
  rowsOf.clear()
  waitingChats = new Set()
  isBack = true
}
