import { useEffect, useRef, useState } from 'react'
import type { ChatBackend } from '@/lib/backend'
import type { HarnessRefusal } from '@/lib/backend/harness-refusal'
import {
  conversationHarnessId,
  type HarnessCatalog,
  type HarnessEntry,
  harnessEntry,
} from '@/lib/harnesses'
import { getSession } from '@/lib/sessions/api'
import { readEarlierPart } from '@/lib/sessions/handover'
import {
  type HandoverChoice,
  PENDING_HANDOVER_KEY,
  type PendingHandover,
  parsePendingHandover,
  pendingHandoverOf,
  type StoredPick,
} from '@/lib/sessions/pending-handover'
import { type Conversation, DEFAULT_SPEED, type Message } from '@/types/chat'
import type { HarnessPick, useHarnessSwitch } from './use-harness-switch'

interface Options {
  /** The harness can wait for the next message, and the chat is one a person
   *  can hand over. Without it there is no pick here at all. */
  enabled: boolean
  backend: ChatBackend
  conversation: Conversation
  catalog: HarnessCatalog
  /** A turn runs: what would go along is still growing. */
  working: boolean
  /** The questions a refusal can lead to. */
  questions: Pick<
    ReturnType<typeof useHarnessSwitch>,
    'askAnyway' | 'offerNewChat'
  >
  /** What the harness has stored with the chat. `askedAt` is how new the chat's
   *  metadata was when it was asked: an event since then is newer. */
  onStored: (pick: StoredPick | null, askedAt: number | undefined) => void
  /** The harness that has the chat, read again. */
  onHarness: (harness: string) => void
  /** One line for the transcript, announced as well. */
  onNotice: (text: string) => void
  announce: (text: string) => void
  onOpenPicker: () => void
  /** A question or a refusal comes: the picker makes room. */
  onInterrupted: () => void
  /** What was picked is not stored, and sends that waited for it must not go
   *  to the agent that has the chat instead. */
  onNotStored: () => void
}

/** What the person wants; without a choice the chat stays where it is. */
interface Wanted {
  harness: string
  choice?: HandoverChoice
}

/** The chat's last message, without lines like "This chat stays with Codex". */
function lastMessageOf(messages: readonly Message[]): string {
  let at = messages.length - 1
  while (messages[at]?.role === 'system') at -= 1
  return messages[at]?.id ?? ''
}

const NOT_SENT = 'Your message was not sent: send it again.'
const IN_COMPOSER = 'Your message is back in the composer.'

/**
 * The agent picked for the chat's next message (`harness::switch` with
 * `when: "next_message"`). The pick is the chat's, in every window the same;
 * this hook only holds one while the call that stores it runs. Of several
 * changes made meanwhile the last one is stored.
 */
export function useHandoverPick(options: Options): {
  /** As stored with the chat. */
  stored: PendingHandover | null
  /** For the picker: what is being stored, else what is. */
  shown: PendingHandover | null
  /** A call runs, or a question it led to is open: nothing is sent meanwhile. */
  busy: boolean
  /** The agent that was picked last while it is so; else null. */
  busyFor: string | null
  /** How many messages would go along now, when that is known. */
  messages?: number
  pick: (target: HarnessEntry, pick: HarnessPick) => void
  /** Another model, effort, speed or option for the picked agent. */
  change: (change: Partial<HandoverChoice>) => void
  /** The chat stays with its agent. Resolves to whether that is stored. */
  takeBack: () => Promise<boolean>
  /** A send came back because the chat was not handed over. Its message is
   *  already back in the composer; `from` had the chat when it was sent. */
  sendRefused: (refusal: HarnessRefusal, from: string) => Promise<void>
  /** As given: the pick is there to be made at all. */
  enabled: boolean
} {
  const { enabled, conversation, catalog, working } = options
  const sessionId = conversation.id
  const harness = conversationHarnessId(conversation)
  const stored = enabled ? pendingHandoverOf(conversation) : null
  const current = useRef({ ...options, stored })
  current.current = { ...options, stored }

  const [wanted, setWanted] = useState<Wanted | null>(null)
  const [busyFor, setBusyFor] = useState<string | null>(null)
  const busy = busyFor !== null
  const latest = useRef<Wanted | null>(null)
  // A yes to "Hand over anyway" holds for every change of that pick. The harness
  // doesn't say it back: after a reload it asks again.
  const confirmed = useRef<string | null>(null)
  useEffect(() => {
    if (confirmed.current !== stored?.harness) confirmed.current = null
  }, [stored?.harness])
  const waiting = useRef<Array<(harness: string | null) => void>>([])
  // The person left the chat: nobody is there for a question.
  const left = useRef(false)
  useEffect(() => {
    left.current = false
    return () => {
      left.current = true
    }
  }, [])

  const nameOf = (id: string) => harnessEntry(catalog, id).name
  // How much goes along: the harness counts it with a pick, and is asked again
  // after a reload and when the chat has grown.
  const at = lastMessageOf(conversation.messages)
  const atRef = useRef(at)
  atRef.current = at
  const [count, setCount] = useState<{ at: string; messages?: number }>()
  const unread = stored !== null && !busy && !working && count?.at !== at
  useEffect(() => {
    if (!unread) return
    let over = false
    void readEarlierPart(sessionId)
      .then((part) => part?.cut?.messages)
      .catch(() => undefined)
      .then((messages) => {
        if (!over) setCount({ at, messages })
      })
    return () => {
      over = true
    }
  }, [unread, at, sessionId])

  // Said once when it comes and once when it goes; one that is there when the
  // page first knows is read like the rest of the chat.
  const said = useRef<{ harness?: string } | null>(null)
  const pickedName = stored && nameOf(stored.harness)
  useEffect(() => {
    if (!enabled) return
    const known = said.current
    said.current = { harness: stored?.harness }
    if (!known || known.harness === stored?.harness) return
    const before = known.harness
    const { announce } = current.current
    if (pickedName)
      announce(
        `Handover pending. ${pickedName} gets this chat with your next message.`,
      )
    else if (before === harness) announce(`${nameOf(harness)} has this chat.`)
    else announce(`This chat stays with ${nameOf(harness)}.`)
  })

  const metadataAt = () => current.current.conversation.serverMetadataUpdatedAt

  /** Reads again who has the chat and who gets its next message. */
  const reread = async (): Promise<{ has: string; next: string } | null> => {
    const askedAt = metadataAt()
    const meta = await getSession(sessionId).catch(() => null)
    const { conversation: chat, onHarness, onStored } = current.current
    // An event that came meanwhile is newer than this answer.
    const newer = metadataAt() !== askedAt
    if (!meta && !newer) return null
    const has = (!newer && meta?.harness) || conversationHarnessId(chat)
    const metadata = newer ? chat.sessionMetadata : meta?.metadata
    const raw = metadata?.[PENDING_HANDOVER_KEY]
    const pick = parsePendingHandover(raw)
    if (!newer) {
      onHarness(has)
      onStored(pick && (raw as StoredPick), askedAt)
    }
    return { has, next: pick?.harness ?? has }
  }

  /** Whether to try again, with the old agent's worker gone. */
  const refused = async (
    { harness: to, choice }: Wanted,
    refusal: HarnessRefusal,
  ): Promise<boolean> => {
    const { questions, onNotice, onInterrupted } = current.current
    onInterrupted()
    // What is stored stands, also behind the question.
    setWanted(null)
    if (choice && !left.current) {
      const target = harnessEntry(catalog, to)
      if (refusal.workerGone)
        return questions.askAnyway(target, refusal.message)
      const pick = { model: choice.model, effort: choice.thinkingLevel }
      if (await questions.offerNewChat(target, refusal, pick)) return false
    }
    onNotice(refusal.message)
    // No refusal but a failure on the way: it may have been stored.
    if (!/^(switch|target|unknown)_/.test(refusal.code ?? '')) await reread()
    return false
  }

  /** Stores it, or what was wanted meanwhile. Answers the harness that gets the
   *  next message by it, null when it was not stored. */
  const store = async (next: Wanted): Promise<string | null> => {
    const askedAt = metadataAt()
    const result = await current.current.backend.pickHarness?.(
      sessionId,
      next.harness,
      next.choice,
    )
    if (latest.current && latest.current !== next) return store(latest.current)
    if (!result) return null
    if (result.status === 'picked') {
      // No word of the pick: nobody knows what became of it.
      if (next.choice && !result.pending) return (await reread())?.next ?? null
      confirmed.current = next.choice?.anyway ? next.harness : null
      current.current.onStored(result.pending, askedAt)
      if (result.messages !== undefined)
        setCount({ at: atRef.current, messages: result.messages })
      return next.harness
    }
    if (await refused(next, result)) {
      const again: Wanted = {
        ...next,
        choice: next.choice && { ...next.choice, anyway: true },
      }
      latest.current = again
      setWanted(again)
      return store(again)
    }
    return latest.current && latest.current !== next
      ? store(latest.current)
      : null
  }

  const want = (next: Wanted): Promise<boolean> => {
    const running = latest.current !== null
    latest.current = next
    setWanted(next)
    setBusyFor(next.harness)
    const answered = new Promise<boolean>((resolve) => {
      waiting.current.push((stored) => resolve(stored === next.harness))
    })
    if (!running) {
      void store(next).then((stored) => {
        // First, or what waits goes out the moment sending is possible.
        if (stored !== latest.current?.harness) current.current.onNotStored()
        latest.current = null
        setWanted(null)
        setBusyFor(null)
        for (const resolve of waiting.current.splice(0)) resolve(stored)
      })
    }
    return answered
  }

  const pickOf = (one: Wanted): PendingHandover | null =>
    one.choice
      ? { harness: one.harness, name: nameOf(one.harness), ...one.choice }
      : null

  const change = (next: Partial<HandoverChoice>) => {
    const base = latest.current
      ? pickOf(latest.current)
      : current.current.stored
    if (!base) return
    const { harness: to, name: _name, ...choice } = { ...base, ...next }
    const { harness: _to, name: _before, ...before } = base
    if (JSON.stringify(choice) === JSON.stringify(before)) return
    const anyway = choice.anyway || confirmed.current === to
    void want({ harness: to, choice: { ...choice, anyway } })
  }

  const sendRefused = async (
    refusal: HarnessRefusal,
    from: string,
  ): Promise<void> => {
    const { questions, onNotice, onOpenPicker, stored: pick } = current.current
    if (refusal.code === 'harness_mismatch') {
      const now = await reread()
      if (now && now.has !== from)
        onNotice(`This chat now runs in ${nameOf(now.has)}. ${NOT_SENT}`)
      else if (refusal.pending)
        onNotice(
          `The next message of this chat goes to ${nameOf(refusal.pending)} now. ${NOT_SENT}`,
        )
      else if (now) {
        // The harness knows of no pick, whatever the chat still says.
        current.current.onStored(null, metadataAt())
        onNotice(`This chat stays with ${nameOf(from)}. ${NOT_SENT}`)
      } else onNotice(`${refusal.message} ${IN_COMPOSER}`)
      return
    }
    if (refusal.workerGone && pick) {
      const { harness: to, name: _name, ...choice } = pick
      // Written down first: whoever has left the chat finds out why.
      onNotice(`${refusal.message} ${IN_COMPOSER}`)
      if (left.current) return
      if (await questions.askAnyway(harnessEntry(catalog, to), refusal.message))
        await want({ harness: to, choice: { ...choice, anyway: true } })
      return
    }
    // The Stop came before the chat moved, or after it.
    if (refusal.code === 'send_stopped') {
      await reread()
      onNotice(`${refusal.message} It is back in the composer.`)
      return
    }
    // The old agent was asked to let go and didn't: the chat has a line of its
    // own with the reason.
    onNotice(
      refusal.reason === 'release_failed'
        ? 'Your message was not sent. It is back in the composer.'
        : `${refusal.message} ${IN_COMPOSER}`,
    )
    if (refusal.code === 'unknown_model') onOpenPicker()
  }

  return {
    enabled,
    stored,
    shown: wanted ? pickOf(wanted) : stored,
    busy,
    busyFor,
    ...(stored && count?.at === at && count.messages !== undefined
      ? { messages: count.messages }
      : {}),
    pick: (target, { model, effort }) =>
      void want({
        harness: target.id,
        choice: { model, thinkingLevel: effort, speed: DEFAULT_SPEED },
      }),
    change,
    takeBack: () => want({ harness }),
    sendRefused,
  }
}
