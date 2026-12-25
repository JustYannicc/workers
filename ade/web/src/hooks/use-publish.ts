import { useCallback, useEffect, useRef, useState } from 'react'
import {
  PUBLISH_CHANGED_FUNCTION_ID,
  type PublishNext,
  type PublishRequest,
  type PublishStatus,
  pullFastForward,
  readNext,
  readPublishStatus,
  startPublish,
} from '@/lib/backend/publish'
import { errText } from '@/lib/errors'
import { subscribeObserved } from '@/lib/observe-events'
import { keepPublishDraft } from '@/lib/publish-drafts'
import { dismissedJobs, rememberDismissed } from '@/lib/script-jobs'

/** How long a run that went through stays on the row. */
export const DONE_FOR_MS = 10_000

export interface Publish {
  /** What is left to do; null until it is known, and outside a checkout. */
  next: PublishNext | null
  /** The run to show: a running one, or how the last one ended. */
  run: PublishStatus | null
  /** The last run, also one that is off the row. */
  last: PublishStatus | null
  /** Between the click and the first word of the run, and while it pulls. */
  waiting: 'start' | 'pull' | null
  /** Why a click came to nothing. */
  error: string | null
  start: (request: PublishRequest) => void
  pull: () => void
  /** Take what ended off the row. */
  close: () => void
  /** Read `next` again if a file changed since. */
  freshen: () => void
}

/**
 * What is left to do in `path`, and the run that does it, on whatever device
 * it was started. Nothing is read or observed without a `path`.
 */
export function usePublish(
  path: string | null,
  {
    /** Read `next` again when this changes. */
    since,
    /** Changes with every file: read again before the next click. */
    files,
    /** Somebody works there: what is known stays until they are done. */
    hold,
  }: { since: string; files: number; hold: boolean },
): Publish {
  const [next, setNext] = useState<{ path: string; next: PublishNext | null }>()
  const [status, setStatus] = useState<{
    path: string
    run: PublishStatus | null
  }>()
  const [waiting, setWaiting] = useState<'start' | 'pull' | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [closed, setClosed] = useState<string | null>(null)
  const latest = useRef({ path, readFor: -1, still: false, busy: false })
  latest.current.path = path
  // Two answers can arrive the other way round: the one asked last counts.
  const asked = useRef({ next: 0, status: 0 })

  const refresh = useCallback(async () => {
    const at = latest.current.path
    if (!at) return
    asked.current.next += 1
    const mine = asked.current.next
    // No checkout, or a worker that is away: no button.
    const read = await readNext(at).catch(() => null)
    if (mine === asked.current.next) setNext({ path: at, next: read })
  }, [])

  const known = next?.path === path ? next : undefined
  const run = status?.path === path ? (status?.run ?? null) : null
  const running = run?.state === 'running'
  const still = (hold && known !== undefined) || running
  latest.current.still = still
  // biome-ignore lint/correctness/useExhaustiveDependencies: `since` is a re-read token
  useEffect(() => {
    if (path && !still) {
      latest.current.readFor = files
      void refresh()
    }
  }, [path, since, still, refresh])

  const follow = useCallback(async () => {
    const at = latest.current.path
    if (!at) return
    asked.current.status += 1
    const mine = asked.current.status
    const read = await readPublishStatus(at).catch(() => undefined)
    // One that wasn't answered says nothing about the run.
    if (read !== undefined && mine === asked.current.status)
      setStatus({ path: at, run: read })
  }, [])

  useEffect(() => {
    if (!path) return
    let over = false
    const offs: (() => void)[] = []
    const observe = (id: string, onEvent: () => void) =>
      subscribeObserved(id, { args: { path } }, onEvent, {
        handler: 'iii::console::publish',
      })
        .then((off) => {
          if (over) off()
          else offs.push(off)
        })
        .catch(() => {})
    observe(PUBLISH_CHANGED_FUNCTION_ID, () => void follow())
    observe('shell::on-git-changed', () => {
      if (!latest.current.still) void refresh()
    })
    void follow()
    return () => {
      over = true
      for (const off of offs) off()
    }
  }, [path, follow, refresh])

  // One that went through goes by itself; the clock of the engine's computer
  // may differ, so only an old one is judged by it.
  const [old, setOld] = useState<string | null>(null)
  const sawRunning = useRef<string | null>(null)
  const { id, state, ended_at_ms: ended = 0, path: root } = run ?? {}
  useEffect(() => {
    if (!id) return
    if (state === 'running') {
      sawRunning.current = id
      return
    }
    if (state !== 'done') return
    const mine = sawRunning.current === id
    // What was typed is used. An older run knows nothing of what is typed now.
    if (mine && root) keepPublishDraft(root)
    const since = mine ? Date.now() : ended
    const timer = setTimeout(
      () => setOld(id),
      Math.max(0, since + DONE_FOR_MS - Date.now()),
    )
    return () => clearTimeout(timer)
  }, [id, state, ended, root])

  const attempt = async (what: 'start' | 'pull', work: () => Promise<void>) => {
    // Not from what is drawn: two clicks can come before the next drawing.
    if (latest.current.busy || running) return
    latest.current.busy = true
    setWaiting(what)
    setError(null)
    try {
      await work()
    } catch (err) {
      setError(errText(err))
    } finally {
      latest.current.busy = false
      setWaiting(null)
      // What didn't start may be because something changed.
      void refresh()
    }
  }

  const hidden = run && (run.id === closed || run.id === old)
  return {
    next: known?.next ?? null,
    run:
      !run || hidden || (!running && dismissedJobs().includes(run.id))
        ? null
        : run,
    last: run,
    waiting,
    error,
    start: (request) =>
      void attempt('start', async () => {
        await startPublish(request)
        await follow()
      }),
    pull: () =>
      void attempt('pull', async () => {
        if (path) await pullFastForward(path)
      }),
    close: () => {
      setError(null)
      if (!run || running) return
      setClosed(run.id)
      rememberDismissed(run.id)
    },
    freshen: () => {
      if (still || latest.current.readFor === files) return
      latest.current.readFor = files
      void refresh()
    },
  }
}
