import { type RefObject, useLayoutEffect, useRef } from 'react'

/** One quiet line, as `.chat-tool-row__head` has it. */
const LINE_PX = 28
/** Ten lines, as in T3 Code; two more rather than a bar for so little. */
const MOST_PX = 288
const SPARE_PX = 2 * LINE_PX

/**
 * A long list of calls keeps to about ten lines and scrolls by itself. What is
 * opened in it, or was never one line (an approval, a sub-agent's card), adds
 * its height: opening a call never makes the reader scroll in a small box.
 *
 * The rows stay in the list as they are; this only sets its height, says at
 * which edge there is more, and keeps a list that was at its end there while
 * calls arrive.
 */
export function useToolList(
  listRef: RefObject<HTMLElement | null>,
  /** The transcript id of a call that somebody is being taken to. */
  target: string | null,
) {
  const observerRef = useRef<ResizeObserver | null>(null)
  const atEndRef = useRef(true)
  const measureRef = useRef(() => {})
  measureRef.current = () => {
    const list = listRef.current
    if (!list) return
    let extra = 0
    let lines = 0
    for (const item of list.children) {
      const { offsetHeight } = item as HTMLElement
      extra += Math.max(0, offsetHeight - LINE_PX)
      lines += Math.min(offsetHeight, LINE_PX)
    }
    const spare = lines > MOST_PX && lines <= MOST_PX + SPARE_PX ? SPARE_PX : 0
    list.style.maxHeight = `${MOST_PX + spare + extra}px`
    if (atEndRef.current) list.scrollTop = list.scrollHeight
    showEdges(list)
  }
  const showEdges = (list: HTMLElement) => {
    const below = list.scrollHeight - list.clientHeight - list.scrollTop
    atEndRef.current = below <= 1
    list.toggleAttribute('data-more-above', list.scrollTop > 1)
    list.toggleAttribute('data-more-below', below > 1)
  }

  // After every draw: a call that arrived is one more row to watch.
  useLayoutEffect(() => {
    const list = listRef.current
    if (!list) return
    measureRef.current()
    if (typeof ResizeObserver === 'undefined') return
    observerRef.current ??= new ResizeObserver(() => measureRef.current())
    for (const item of list.children) observerRef.current.observe(item)
  })
  useLayoutEffect(
    () => () => {
      observerRef.current?.disconnect()
      observerRef.current = null
    },
    [],
  )

  // Before the chat itself goes there: it can't see that the row is scrolled
  // away in here.
  useLayoutEffect(() => {
    const list = listRef.current
    const row =
      target && list
        ? Array.from(
            list.querySelectorAll<HTMLElement>('[data-message-row]'),
          ).find((one) => one.dataset.messageRow?.split(' ').includes(target))
        : null
    if (!list || !row) return
    const top = row.getBoundingClientRect().top - list.getBoundingClientRect().top
    if (top >= 0 && top + LINE_PX <= list.clientHeight) return
    atEndRef.current = false
    list.scrollTop += top - (list.clientHeight - LINE_PX) / 2
    showEdges(list)
  }, [target, listRef])

  return { onScroll: () => listRef.current && showEdges(listRef.current) }
}

/**
 * Whether something between `target` and the chat's list takes a scroll up for
 * itself. At its own top it hands the wheel on, and then the chat moves.
 */
export function scrollsUpInside(
  target: EventTarget | null,
  list: HTMLElement | null,
): boolean {
  for (
    let element = target instanceof Element ? target : null;
    element && element !== list;
    element = element.parentElement
  ) {
    if (element.scrollTop <= 0) continue
    const { overflowY } = getComputedStyle(element)
    if (overflowY === 'auto' || overflowY === 'scroll') return true
  }
  return false
}
