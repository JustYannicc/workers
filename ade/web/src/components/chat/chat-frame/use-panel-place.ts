import { type RefObject, useLayoutEffect, useState } from 'react'
import { type ChatFrame, panelBelowHeight } from '@/lib/chat-frame'

export type PanelPlace = (
  | { at: 'beside' }
  | { at: 'over' }
  | { at: 'below'; height: number }
) & {
  /** The height of the message box: a panel over the chat ends above it. */
  box: number
}

/**
 * Where the panel stands just now: where the frame says, unless a panel below
 * would take the room the conversation needs. `body` holds the conversation
 * and, last, the message box.
 */
export function usePanelPlace(
  frame: ChatFrame,
  body: RefObject<HTMLElement | null>,
  phone: boolean,
): PanelPlace {
  const [height, setHeight] = useState<number | null>(null)
  const [box, setBox] = useState(0)
  useLayoutEffect(() => {
    const element = body.current
    const whole = element?.closest<HTMLElement>('.chat-frame')
    if (phone || !element || !whole) return
    const read = () => {
      const footer = element.querySelector<HTMLElement>(':scope > footer')
      setBox(footer?.offsetHeight ?? 0)
      const above =
        element.getBoundingClientRect().top - whole.getBoundingClientRect().top
      setHeight(
        panelBelowHeight({
          height: whole.clientHeight,
          taken: above + (footer?.offsetHeight ?? 0),
          em: Number.parseFloat(getComputedStyle(element).fontSize) || 16,
        }),
      )
    }
    read()
    if (typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(read)
    observer.observe(whole)
    const footer = element.querySelector(':scope > footer')
    if (footer) observer.observe(footer)
    return () => observer.disconnect()
  }, [phone, body])
  if (frame.panel !== 'below') return { at: frame.panel, box }
  return !phone && height !== null
    ? { at: 'below', height, box }
    : { at: 'over', box }
}
