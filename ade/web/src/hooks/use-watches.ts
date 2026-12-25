/**
 * The state of each watch this chat's observers belong to. It is read when
 * the panel comes into sight and again whenever `reread` changes, never on an
 * interval. The chat's own record of the watch's event is what moves
 * `reread`: an observer of the console's own would count as somebody
 * listening, and keep a watch going that the chat has given up.
 */
import { useCallback, useEffect, useMemo, useState } from 'react'
import {
  disposeSessionObserver,
  type SessionObserverInfo,
} from '@/lib/backend/observers'
import { getIiiClient } from '@/lib/iii-client'
import {
  parseWatch,
  type WatchState,
  type WatchTarget,
  watchTarget,
} from '@/lib/watches'

export interface ChatWatch extends WatchTarget {
  state: WatchState
  /** This chat's observers of it, those that have ended too. */
  observers: readonly SessionObserverInfo[]
}

async function callWatch(
  target: WatchTarget,
  verb: 'watch-status' | 'unwatch',
) {
  const client = await getIiiClient()
  return parseWatch(
    await client.call(
      `${target.prefix}::${verb}`,
      { watch_id: target.watchId },
      target.namespace ? { namespace: target.namespace } : undefined,
    ),
  )
}

const messageOf = (error: unknown) =>
  error instanceof Error ? error.message : String(error)

export function useWatches(
  /** The section's rows, active observers first. */
  rows: readonly SessionObserverInfo[],
  {
    sessionId,
    live,
    active,
    reread,
  }: {
    sessionId: string
    /** The ids of the observers that are still there. */
    live: ReadonlySet<string>
    active: boolean
    reread: string
  },
) {
  const [states, setStates] = useState<ReadonlyMap<string, WatchState>>(
    new Map(),
  )
  const groups = useMemo(() => {
    const byKey = new Map<
      string,
      { target: WatchTarget; observers: SessionObserverInfo[] }
    >()
    for (const observer of rows) {
      const target = watchTarget(observer)
      if (!target) continue
      const group = byKey.get(target.key)
      if (group) group.observers.push(observer)
      else byKey.set(target.key, { target, observers: [observer] })
    }
    return byKey
  }, [rows])

  const keys = [...groups.keys()].sort().join('\n')
  // biome-ignore lint/correctness/useExhaustiveDependencies: keys stands for groups, reread is a re-read token
  useEffect(() => {
    if (!active || groups.size === 0) return
    let current = true
    for (const { target } of groups.values()) {
      // A worker without `watch-status`, or one that fails, leaves the
      // observer's own row in place.
      callWatch(target, 'watch-status')
        .catch(() => null)
        .then((state) => {
          if (!current) return
          setStates((all) => {
            const next = new Map(all)
            if (state) next.set(target.key, state)
            else next.delete(target.key)
            return next
          })
        })
    }
    return () => {
      current = false
    }
  }, [active, keys, reread])

  /** The rows with one per watch, and the watch that stands in each. */
  const listing = useMemo(() => {
    const byRow = new Map<string, ChatWatch>()
    const covered = new Set<string>()
    for (const [key, { target, observers }] of groups) {
      const state = states.get(key)
      if (!state) continue
      // Details open on the observer that is there, else on the last one.
      const row = live.has(observers[0].id)
        ? observers[0]
        : observers[observers.length - 1]
      byRow.set(row.id, { ...target, state, observers })
      for (const observer of observers)
        if (observer !== row) covered.add(observer.id)
    }
    return { rows: rows.filter((row) => !covered.has(row.id)), byRow }
  }, [groups, live, rows, states])

  /**
   * End the watch, then remove its observers. In this order a failure loses
   * nothing: a watch that cannot be stopped keeps its observer, and an
   * observer that cannot be removed has nothing left to deliver.
   */
  const turnOff = useCallback(
    async (watch: ChatWatch) => {
      if (watch.state.live) {
        let state: WatchState | null
        try {
          state = await callWatch(watch, 'unwatch')
        } catch (error) {
          throw new Error(
            `Still watching, and this chat is still told: ${messageOf(error)}`,
          )
        }
        const ended: WatchState = state ?? {
          ...watch.state,
          live: false,
          status: 'stopped',
          stoppedBecause: 'unwatched',
        }
        setStates((all) => new Map(all).set(watch.key, ended))
      }
      try {
        const client = await getIiiClient()
        for (const { id } of watch.observers)
          if (live.has(id)) await disposeSessionObserver(client, id, sessionId)
      } catch (error) {
        throw new Error(
          `The watch is off, but its observer is still listed: ${messageOf(error)}`,
        )
      }
    },
    [live, sessionId],
  )

  return { ...listing, turnOff }
}
