import { type RefObject, useEffect, useRef } from 'react'
import { isAtTail, TAIL_RETURN_DISTANCE_PX } from './tail-scroll'

const SCROLL_KEYS = new Set([
  'ArrowUp',
  'ArrowDown',
  'PageUp',
  'PageDown',
  'Home',
  'End',
  ' ',
])

/** A swipe over a table or code: a trackpad adds a little up and down to it,
 *  and Shift turns a mouse wheel sideways. */
export function isSidewaysWheel(
  wheel: Pick<WheelEvent, 'deltaX' | 'deltaY' | 'shiftKey'>,
): boolean {
  return wheel.shiftKey || Math.abs(wheel.deltaX) > Math.abs(wheel.deltaY)
}

/** Typing in a box inside the list scrolls nothing. */
function isTyping(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement &&
    (target.isContentEditable || target.matches('input, textarea, select'))
  )
}

/**
 * Calls back when a person scrolls `list`: wheel, finger, keys, scroll bar or
 * a selection dragged past the edge. A scroll event alone can't tell: the
 * list's own writes and a layout that shrinks send the same one.
 */
export function onReaderScroll(
  list: HTMLElement,
  callback: () => void,
): () => void {
  const stop = new AbortController()
  const options = { passive: true, signal: stop.signal }
  let held = false
  let finger: { x: number; y: number } | null = null
  const lift = () => {
    finger = null
  }
  list.addEventListener(
    'wheel',
    (event) => {
      if (event.deltaY !== 0 && !isSidewaysWheel(event)) callback()
    },
    options,
  )
  list.addEventListener(
    'touchstart',
    ({ touches: [touch] }) => {
      finger = touch ? { x: touch.clientX, y: touch.clientY } : null
    },
    options,
  )
  list.addEventListener(
    'touchmove',
    ({ touches: [touch] }) => {
      if (!touch || !finger) return
      const down = Math.abs(touch.clientY - finger.y)
      if (down > 0 && down >= Math.abs(touch.clientX - finger.x)) callback()
    },
    options,
  )
  list.addEventListener('touchend', lift, options)
  list.addEventListener('touchcancel', lift, options)
  list.addEventListener(
    'keydown',
    (event) => {
      if (SCROLL_KEYS.has(event.key) && !isTyping(event.target)) callback()
    },
    options,
  )
  list.addEventListener(
    'mousedown',
    () => {
      held = true
    },
    options,
  )
  window.addEventListener(
    'mouseup',
    () => {
      held = false
    },
    options,
  )
  list.addEventListener(
    'scroll',
    () => {
      if (held) callback()
    },
    options,
  )
  return () => stop.abort()
}

/**
 * Whether a scroll is a person coming back to the end after having left it.
 * Both halves matter: a jump that lands near the end stays where it landed,
 * and the first pixels up, with the end still near, don't turn into a way back
 * at the slightest move down.
 */
export function useTailReturn(
  containerRef: RefObject<HTMLElement | null>,
  /** False while the empty chat shows: there is no list then. */
  mounted: boolean,
) {
  const state = useRef({ person: false, left: false })
  useEffect(() => {
    const container = containerRef.current
    if (!mounted || !container) return
    return onReaderScroll(container, () => {
      state.current.person = true
    })
  }, [containerRef, mounted])
  return state
}

/** Notes where a paused list stands; true for a person on the way back. */
export function isReturning(
  state: { person: boolean; left: boolean },
  container: HTMLElement,
): boolean {
  if (!isAtTail(container, TAIL_RETURN_DISTANCE_PX)) state.left = true
  return state.person && state.left
}
