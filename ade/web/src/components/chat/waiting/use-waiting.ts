import { useCallback, useEffect, useRef, useState } from 'react'
import type { ChatBackend } from '@/lib/backend/types'
import {
  readAgainIn,
  type WaitingEntry,
  type WaitingList,
} from './waiting-list'

/** How long a reading that failed waits for the next one. */
const TRY_AGAIN_MS = 5_000
/** The longest a timer can wait. */
const LONGEST_MS = 2 ** 31 - 1
/** A Stop that changed nothing by then can be pressed again. */
const STOP_PENDING_MS = 10_000

export interface Waiting {
  list: WaitingList | null
  /** The entries a Stop is out for. */
  stopping: ReadonlySet<string>
  /** Why the last Stop did nothing, and what it was meant for. */
  stopError: { id: string; why: string } | null
  stop: (entries: readonly WaitingEntry[], asked?: boolean) => Promise<void>
}

/** The same but for the clock: nothing to draw again. */
const isSame = (a: WaitingList, b: WaitingList) =>
  Math.abs(a.skewMs - b.skewMs) < 1_000 &&
  JSON.stringify([a.entries, a.unknown, a.turnStartedMs]) ===
    JSON.stringify([b.entries, b.unknown, b.turnStartedMs])

const NONE: ReadonlySet<string> = new Set()
const reasonOf = (error: unknown) =>
  error instanceof Error ? error.message : String(error)

/**
 * What the chat waits for, as the harness lists it: read when the chat opens,
 * when the harness rings, and every few seconds while something is in it whose
 * end nobody announces.
 */
export function useWaiting({
  conversationId,
  enabled,
  waitingList,
  onWaitingChanged,
  stopWaiting,
}: {
  conversationId: string
  enabled: boolean
  waitingList: ChatBackend['waitingList']
  onWaitingChanged: ChatBackend['onWaitingChanged']
  stopWaiting: ChatBackend['stopWaiting']
}): Waiting {
  const [known, setKnown] = useState<{ of: string; list: WaitingList } | null>(
    null,
  )
  const [stopping, setStopping] = useState(NONE)
  const [stopError, setStopError] = useState<Waiting['stopError']>(null)
  const readAgain = useRef<() => void>(() => {})

  useEffect(() => {
    setStopping(NONE)
    setStopError(null)
    if (!enabled || !waitingList) {
      setKnown(null)
      return
    }
    let left = false
    let reading = false
    let rung = false
    let timer: ReturnType<typeof setTimeout> | undefined
    const lookAgainIn = (ms: number) => {
      timer = setTimeout(
        () => {
          // A tab nobody sees asks nobody; it reads when it is seen again.
          if (document.hidden) lookAgainIn(TRY_AGAIN_MS)
          else void read()
        },
        Math.min(ms, LONGEST_MS),
      )
    }
    const read = async () => {
      if (reading) {
        rung = true
        return
      }
      reading = true
      rung = false
      clearTimeout(timer)
      const list = await waitingList(conversationId).catch(() => null)
      reading = false
      if (left) return
      // A failed reading says nothing: what was known stays, and is read again.
      if (list) {
        setKnown((now) =>
          now?.of === conversationId && isSame(now.list, list)
            ? now
            : { of: conversationId, list },
        )
        const there = new Set(list.entries.map((entry) => entry.id))
        setStopping((now) => {
          const still = [...now].filter((id) => there.has(id))
          return still.length === now.size ? now : new Set(still)
        })
        // What it was about has ended after all.
        setStopError((now) => (now && there.has(now.id) ? now : null))
      }
      if (rung) void read()
      else {
        const next = list
          ? readAgainIn(list, Date.now() + list.skewMs)
          : TRY_AGAIN_MS
        if (next !== null) lookAgainIn(next)
      }
    }
    readAgain.current = () => void read()
    void read()
    const off = onWaitingChanged?.(conversationId, () => void read())
    return () => {
      left = true
      clearTimeout(timer)
      off?.()
    }
  }, [conversationId, enabled, waitingList, onWaitingChanged])

  const stop = useCallback(
    async (entries: readonly WaitingEntry[], asked = false) => {
      if (!stopWaiting || entries.length === 0) return
      const ids = entries.map((entry) => entry.id)
      setStopError(null)
      setStopping((now) => new Set([...now, ...ids]))
      const giveBack = (gone: readonly string[]) =>
        setStopping(
          (now) => new Set([...now].filter((id) => !gone.includes(id))),
        )
      const failed: { id: string; why: string }[] = []
      const ended: string[] = []
      await Promise.all(
        ids.map((id) =>
          stopWaiting(conversationId, id, asked).then(
            (stopped) => {
              if (!stopped) ended.push(id)
            },
            (error: unknown) => {
              failed.push({ id, why: reasonOf(error) })
            },
          ),
        ),
      )
      // Nothing was left to stop: the next reading takes it out.
      if (ended.length > 0) giveBack(ended)
      if (failed.length > 0) {
        giveBack(failed.map(({ id }) => id))
        setStopError(failed[0])
      }
      readAgain.current()
      setTimeout(() => giveBack(ids), STOP_PENDING_MS)
    },
    [conversationId, stopWaiting],
  )

  return {
    list: known?.of === conversationId ? known.list : null,
    stopping,
    stopError,
    stop,
  }
}
