import { type RefObject, useEffect, useRef } from 'react'

/** A look may let its words come in; by then they are there. */
const SETTLED_MS = 1_000
/** Less than this of them is nothing to read. */
const LEAST_PX = 8

/** Whether the words in this box can be seen at all. That something lies over
 *  them isn't found here. */
export function wordsShown(
  box: HTMLElement,
  /** Which words have to be seen. */
  which = '[data-message-words]',
): boolean {
  const frame = box.getBoundingClientRect()
  const words = box.querySelector<HTMLElement>(which)
  // The whole chat is out of sight, or the words stand below the look.
  if (frame.width === 0 || !words?.textContent?.trim()) return true
  const all = { opacityProperty: true, visibilityProperty: true }
  if (words.checkVisibility?.(all) === false)
    // Hidden with all around it, that isn't the look's doing.
    return box.checkVisibility?.(all) === false
  let { top, right, bottom, left } = words.getBoundingClientRect()
  for (
    let around = words.parentElement;
    around && around !== box.parentElement;
    around = around.parentElement
  ) {
    const { overflowX, overflowY } = getComputedStyle(around)
    if (around !== box && overflowX === 'visible' && overflowY === 'visible')
      continue
    const edge = around.getBoundingClientRect()
    top = Math.max(top, edge.top)
    right = Math.min(right, edge.right)
    bottom = Math.min(bottom, edge.bottom)
    left = Math.max(left, edge.left)
  }
  return bottom - top >= LEAST_PX && right - left >= LEAST_PX
}

/** Tells when a worker's look keeps the words of a message out of sight. */
export function useWordsShown(
  box: RefObject<HTMLElement | null>,
  /** The worker's code that draws in it: new code is looked at again. */
  code: unknown,
  onHidden: () => void,
  which?: string,
): void {
  const tell = useRef(onHidden)
  useEffect(() => {
    tell.current = onHidden
  })
  useEffect(() => {
    const element = box.current
    if (!code || !element) return
    let timer: ReturnType<typeof setTimeout>
    const look = () => {
      clearTimeout(timer)
      timer = setTimeout(() => {
        if (!wordsShown(element, which)) tell.current()
      }, SETTLED_MS)
    }
    look()
    const observer =
      typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(look)
    observer?.observe(element)
    return () => {
      clearTimeout(timer)
      observer?.disconnect()
    }
  }, [box, code, which])
}
