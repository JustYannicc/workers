import {
  type RefObject,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import {
  type ChatFrame,
  type PanelBelowRoom,
  panelBelowRoom,
} from '@/lib/chat-frame'

export type PanelPlace = (
  | { at: 'beside' }
  | { at: 'over' }
  | ({ at: 'below' } & PanelBelowRoom)
) & {
  /** The height of the message box: a panel over the chat ends above it. */
  box: number
}

/**
 * Where the panel stands just now: where the frame says, unless a panel below
 * would take the room the conversation needs. `body` holds the conversation
 * and, last, the message box; `framed` says whether the chat has a frame, so
 * that one drawn later is measured too.
 */
export function usePanelPlace(
  frame: ChatFrame,
  body: RefObject<HTMLElement | null>,
  { phone, framed }: { phone: boolean; framed: boolean },
): PanelPlace {
  const [room, setRoom] = useState<PanelBelowRoom | null>(null)
  const [box, setBox] = useState(0)
  useLayoutEffect(() => {
    const element = body.current
    const whole = element?.closest<HTMLElement>('.chat-frame')
    if (phone || !framed || !element || !whole) return
    let footer: HTMLElement | null = null
    const read = () => {
      const now = element.querySelector<HTMLElement>(':scope > footer')
      if (now !== footer) {
        if (footer) observer?.unobserve(footer)
        if (now) observer?.observe(now)
        footer = now
      }
      const taken =
        element.getBoundingClientRect().top - whole.getBoundingClientRect().top
      setBox(footer?.offsetHeight ?? 0)
      setRoom((before) => {
        const next = panelBelowRoom(
          {
            height: whole.clientHeight,
            taken: taken + (footer?.offsetHeight ?? 0),
            em: Number.parseFloat(getComputedStyle(element).fontSize) || 16,
          },
          before !== null,
        )
        return next &&
          before &&
          next.height === before.height &&
          next.most === before.most
          ? before
          : next
      })
    }
    const observer =
      typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(read)
    observer?.observe(whole)
    // The header above it grows (a chip, a second line): then this shrinks.
    observer?.observe(element)
    read()
    return () => observer?.disconnect()
  }, [phone, framed, body])
  if (frame.panel !== 'below') return { at: frame.panel, box }
  return !phone && room ? { at: 'below', ...room, box } : { at: 'over', box }
}

/** Counts what starts to wait for the person: each new id is one more, one
 *  that is answered, or the same ones drawn again, are not. */
export function useNewWaits(ids: readonly string[]): number {
  const [count, setCount] = useState(0)
  const known = useRef<ReadonlySet<string>>(new Set())
  const key = ids.join('\n')
  useEffect(() => {
    const now = new Set(key === '' ? [] : key.split('\n'))
    const isNew = [...now].some((id) => !known.current.has(id))
    known.current = now
    if (isNew) setCount((n) => n + 1)
  }, [key])
  return count
}
