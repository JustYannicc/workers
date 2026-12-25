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
