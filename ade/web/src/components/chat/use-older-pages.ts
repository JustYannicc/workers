import { useCallback, useEffect, useRef, useState } from 'react'

/** Upward movement after a pause no longer than this is still the same flick. */
const FLICK_GAP_MS = 250

/** So many pages at most are read to find the question of a turn. */
export const MOST_PAGES_FOR_A_QUESTION = 8

/**
 * A page of folded turns adds little height, so the top of the list stays in
 * view and would ask for the next page, and the next. After one has landed the
 * list is `held`: it reads no further until the reader heads up once more. What
 * is left of the same flick doesn't count, or one would load page after page.
 */
export function useOlderHold() {
  const [held, setHeld] = useState(false)
  const lastUpRef = useRef(Number.NEGATIVE_INFINITY)
  /** The reader moves up, also at the very top, where nothing scrolls. */
  const movedUp = useCallback(() => {
    const now = performance.now()
    if (now - lastUpRef.current > FLICK_GAP_MS) setHeld(false)
    lastUpRef.current = now
  }, [])
  /** A finger, the mouse or a key goes down: what follows is a new movement. */
  const touched = useCallback(() => {
    lastUpRef.current = Number.NEGATIVE_INFINITY
  }, [])
  return { held, hold: setHeld, movedUp, touched }
}

/**
 * Reads older pages while the chat begins with the line of a turn whose
 * question is `missing`: "Worked for 9s" says nothing without it. Returns
 * whether it still looks.
 */
export function useQuestionAbove({
  missing,
  ready,
  firstId,
  load,
}: {
  missing: boolean
  /** A page can be asked for now. */
  ready: boolean
  /** The first message there is: another one means that a page landed. */
  firstId: string | undefined
  load: () => void
}): boolean {
  const [asked, setAsked] = useState(0)
  const looks = missing && asked < MOST_PAGES_FOR_A_QUESTION
  // biome-ignore lint/correctness/useExhaustiveDependencies: a page that landed is the reason to ask for the next one.
  useEffect(() => {
    if (!missing) setAsked(0)
    if (!looks || !ready) return
    setAsked((count) => count + 1)
    load()
  }, [missing, looks, ready, firstId, load])
  return looks
}
