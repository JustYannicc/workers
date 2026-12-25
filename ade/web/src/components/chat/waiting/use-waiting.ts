import { useCallback, useEffect, useRef, useState } from 'react'
import type { ChatBackend } from '@/lib/backend/types'
import {
  endsUnheard,
  type WaitingEntry,
  type WaitingList,
} from './waiting-list'

/** How often a list is read again whose end nothing rings for. */
const LOOK_AGAIN_MS = 5_000
/** A Stop that changed nothing by then can be pressed again. */
const STOP_PENDING_MS = 10_000

export interface Waiting {
  list: WaitingList | null
  /** The entries a Stop is out for. */
  stopping: ReadonlySet<string>
  /** Why the last Stop did nothing. */
  stopError: string | null
  stop: (entries: readonly WaitingEntry[], asked?: boolean) => Promise<void>
}

/** The same but for the clock: nothing to draw again. */
const isSame = (a: WaitingList, b: WaitingList) =>
  Math.abs(a.skewMs - b.skewMs) < 1_000 &&
  JSON.stringify([a.entries, a.unknown]) ===
    JSON.stringify([b.entries, b.unknown])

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
  const [stopError, setStopError] = useState<string | null>(null)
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
    const lookAgainLater = () => {
      timer = setTimeout(() => {
        // A tab nobody sees asks nobody; it reads when it is seen again.
        if (document.hidden) lookAgainLater()
        else void read()
      }, LOOK_AGAIN_MS)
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
      }
      if (rung) void read()
      else if (!list || list.entries.some(endsUnheard)) lookAgainLater()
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
      await Promise.all(
        ids.map((id) =>
          stopWaiting(conversationId, id, asked).catch((error: unknown) => {
            failed.push({ id, why: reasonOf(error) })
          }),
        ),
      )
      if (failed.length > 0) {
        giveBack(failed.map(({ id }) => id))
        setStopError(failed[0].why)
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
