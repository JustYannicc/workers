import { type ReactNode, useEffect, useRef, useState } from 'react'

/** A window left for a moment goes on as it is: a message sent just before is
    on its way through state that somebody may still wait for. */
const HOLD_AFTER_MS = 10_000
/** How far behind a hidden window may be. */
const STEP_MS = 5_000

/**
 * `value`, but in a window nobody can see only every few seconds. Everything
 * that draws from it rests in between. Looked at again, the window has the
 * newest value at once.
 *
 * Only for what draws. Anything that acts on the value (sends, answers, marks,
 * makes a sound) needs every change, also in a hidden window.
 */
export function useHeldWhileHidden<T>(value: T): T {
  const [held, setHeld] = useState<{ value: T } | null>(null)
  const latest = useRef(value)
  useEffect(() => {
    latest.current = value
  })

  useEffect(() => {
    let start: ReturnType<typeof setTimeout> | undefined
    let step: ReturnType<typeof setInterval> | undefined
    const stop = () => {
      clearTimeout(start)
      clearInterval(step)
    }
    const take = () =>
      setHeld((current) =>
        current && Object.is(current.value, latest.current)
          ? current
          : { value: latest.current },
      )
    const update = () => {
      stop()
      if (!document.hidden) {
        setHeld(null)
        return
      }
      start = setTimeout(() => {
        take()
        step = setInterval(take, STEP_MS)
      }, HOLD_AFTER_MS)
    }
    update()
    document.addEventListener('visibilitychange', update)
    return () => {
      stop()
      document.removeEventListener('visibilitychange', update)
    }
  }, [])

  return held ? held.value : value
}

/** Children that only draw: in a window nobody sees they get their new props
    every few seconds. React leaves an element that is the same as it is. */
export function DrawnWhileSeen({ children }: { children: ReactNode }) {
  return useHeldWhileHidden(children)
}
