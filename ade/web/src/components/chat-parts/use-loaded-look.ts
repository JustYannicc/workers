import {
  type ComponentType,
  memo,
  useCallback,
  useEffect,
  useRef,
  useState,
} from 'react'
import {
  clearPartMarks,
  keepMarkFresh,
  markPartStarting,
  partHung,
} from '@/lib/chat-parts'

/** How long the place stays quiet for a chosen look before the ADE's own
 *  takes it. */
export const PATIENCE_MS = 1_500

/** A look that is code, for a place whose props are `P`. */
export interface CodeLook<P> {
  key: string
  revision: string
  load(): Promise<{ default: ComponentType<P> }>
}

export type LoadedLook<P> =
  | { is: 'waiting' }
  /** Not there after its time. */
  | { is: 'late' }
  | { is: 'failed' }
  /** This very code never came back from its first draw on an earlier visit. */
  | { is: 'hung' }
  | {
      is: 'ready'
      Body: ComponentType<P>
      version: number
      /** Of this very code: the offer may have moved on already. */
      revision: string
    }

const WAITING = { is: 'waiting' } as const

let versions = 0

/**
 * The code of the chosen look. A hot reload keeps the last version until the
 * new one is there; a worker that leaves takes its code along, so that it
 * comes back with what it has by then.
 */
export function useLoadedLook<P extends object>(
  /** Names it in the marks of its starts. */
  chosen: string,
  part: CodeLook<P> | undefined,
): { state: LoadedLook<P>; retry: () => void } {
  // What was loaded counts for the look it was loaded for: another choice
  // starts with nothing, however long its own code takes.
  const [loaded, setLoaded] = useState<{ of: string; state: LoadedLook<P> }>({
    of: chosen,
    state: WAITING,
  })
  const state = loaded.of === chosen ? loaded.state : WAITING
  const setState = useCallback(
    (next: (now: LoadedLook<P>) => LoadedLook<P>) =>
      setLoaded((all) => {
        const now = all.of === chosen ? all.state : WAITING
        return { of: chosen, state: next(now) }
      }),
    [chosen],
  )
  const [attempt, setAttempt] = useState(0)

  // biome-ignore lint/correctness/useExhaustiveDependencies: `attempt` is the person trying it again.
  useEffect(() => {
    if (!part) {
      setState((now) => (now.is === 'late' ? now : WAITING))
      return
    }
    if (partHung(chosen, part.revision)) {
      setState(() => ({ is: 'hung' }))
      return
    }
    let live = true
    const mark = markPartStarting(chosen, part.revision)
    const settled = keepMarkFresh(mark)
    const settle = (next: LoadedLook<P>) => {
      settled()
      mark.end()
      if (live) setState(() => next)
    }
    Promise.resolve()
      // An effect undone in the meantime asks for nothing.
      .then(() => (live ? part.load() : undefined))
      .then(
        (module) => {
          const Body = module?.default
          settle(
            Body
              ? {
                  is: 'ready',
                  Body: memo(Body) as ComponentType<P>,
                  version: ++versions,
                  revision: part.revision,
                }
              : { is: 'failed' },
          )
        },
        (error) => {
          console.error(`[iii-ui] ${part.key} didn't load`, error)
          settle({ is: 'failed' })
        },
      )
    return () => {
      live = false
      settled()
      mark.end()
    }
  }, [chosen, part, attempt, setState])

  const waits = state.is === 'waiting'
  // Each choice has its own time.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `chosen` starts it again.
  useEffect(() => {
    if (!waits) return
    const timer = setTimeout(
      () => setState((now) => (now.is === 'waiting' ? { is: 'late' } : now)),
      PATIENCE_MS,
    )
    return () => clearTimeout(timer)
  }, [waits, chosen, setState])

  const retry = useCallback(() => {
    clearPartMarks(chosen)
    setState(() => WAITING)
    setAttempt((n) => n + 1)
  }, [chosen, setState])
  return { state, retry }
}

/** Runs `then` once, unless what waits has gone by that time. */
export function useAfter(ms: number, then: () => void): void {
  const latest = useRef(then)
  useEffect(() => {
    latest.current = then
  })
  useEffect(() => {
    const timer = setTimeout(() => latest.current(), ms)
    return () => clearTimeout(timer)
  }, [ms])
}
