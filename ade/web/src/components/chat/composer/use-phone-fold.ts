import { type RefObject, useEffect, useState } from 'react'

/** A finger that moved this far pulled the conversation; it tapped nothing. */
const PULL_PX = 10

/** The pane the message box belongs to; what a sheet or a menu opens is outside it. */
const PANE = '[data-chat-session-id]'

/** Whoever types here has the message box open. */
const FIELD = '[contenteditable="true"], textarea, input'

/**
 * A phone's message box is one line while nobody writes, and opens with a tap
 * on it (T3 Code's `isComposerCollapsedMobile`).
 *
 * What it never does is fold under a finger. iOS takes the focus from the field
 * on the way to a button, so a box that folds on blur moves the button away
 * before the tap lands. It folds in two cases only: a finished tap elsewhere in
 * the chat, and a finished pull on the conversation while nobody types.
 */
export function usePhoneFold(
  shellRef: RefObject<HTMLElement | null>,
  { enabled, held }: { enabled: boolean; held: boolean },
): { folded: boolean; unfold: () => void } {
  const [open, setOpen] = useState(false)

  useEffect(() => {
    const shell = shellRef.current
    // Without a pane around it, the page: a box that folds has to open again.
    const pane = shell?.closest<HTMLElement>(PANE) ?? shell?.ownerDocument.body
    if (!enabled || !shell || !pane) return
    const outside = (event: Event) =>
      event.target instanceof Node && !shell.contains(event.target)
    const typing = () =>
      shell.contains(document.activeElement) &&
      document.activeElement?.matches(FIELD) === true

    const onFocus = (event: FocusEvent) => {
      if (event.target instanceof Element && event.target.matches(FIELD))
        setOpen(true)
    }
    const onClick = (event: MouseEvent) => {
      if (outside(event)) setOpen(false)
      // A field that kept the focus while the box folded gets no new one.
      else if (event.target instanceof Element && event.target.closest(FIELD))
        setOpen(true)
    }
    let start: Touch | null = null
    let pulled = false
    const onTouchStart = (event: TouchEvent) => {
      start = outside(event) ? (event.touches[0] ?? null) : null
      pulled = false
    }
    const onTouchMove = (event: TouchEvent) => {
      const now = event.touches[0]
      if (start && now && Math.abs(now.clientY - start.clientY) > PULL_PX)
        pulled = true
    }
    const onTouchEnd = (event: TouchEvent) => {
      if (pulled && event.touches.length === 0 && !typing()) setOpen(false)
    }

    if (typing()) setOpen(true)
    shell.addEventListener('focusin', onFocus)
    // On the pane, not the document: iOS sends no click to the document for a
    // tap on plain text.
    pane.addEventListener('click', onClick)
    pane.addEventListener('touchstart', onTouchStart, { passive: true })
    pane.addEventListener('touchmove', onTouchMove, { passive: true })
    pane.addEventListener('touchend', onTouchEnd, { passive: true })
    return () => {
      shell.removeEventListener('focusin', onFocus)
      pane.removeEventListener('click', onClick)
      pane.removeEventListener('touchstart', onTouchStart)
      pane.removeEventListener('touchmove', onTouchMove)
      pane.removeEventListener('touchend', onTouchEnd)
    }
  }, [shellRef, enabled])

  return { folded: enabled && !held && !open, unfold: () => setOpen(true) }
}
