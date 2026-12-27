import { type RefObject, useEffect, useRef } from 'react'
import { DESKTOP_POINTER_QUERY } from '@/hooks/use-media-query'

const ROW = '.composer-desktop-toolbar, .composer-mobile-toolbar'
/** What a control of the row opens is drawn outside the message box. */
const POPUP = '[role="dialog"], [role="listbox"], [role="menu"]'
const PLUS =
  '[data-chat-options-trigger], [aria-label="attach files, model and settings"]'

const onPage = (node: HTMLElement) =>
  node.isConnected && node.checkVisibility?.() !== false

/**
 * Controls of the row come and go: Stop gives way to the microphone, a choice
 * back at its default to "+". One that goes with the focus on it hands the focus
 * on, or the keyboard would be back at the top of the page.
 */
export function useRowFocus(shellRef: RefObject<HTMLElement | null>): void {
  const last = useRef<HTMLElement | null>(null)

  useEffect(() => {
    const shell = shellRef.current
    if (!shell) return
    const onFocus = ({ target }: FocusEvent) => {
      const control = target as HTMLElement
      last.current = control.closest(ROW) ? control : null
    }
    // Whoever goes on somewhere else by hand stays there.
    const onPress = ({ target }: PointerEvent) => {
      if (target instanceof Element && !target.closest(POPUP))
        last.current = null
    }
    shell.addEventListener('focusin', onFocus)
    document.addEventListener('pointerdown', onPress, true)
    return () => {
      shell.removeEventListener('focusin', onFocus)
      document.removeEventListener('pointerdown', onPress, true)
    }
  }, [shellRef])

  // After every render: any of them can take the control away.
  useEffect(() => {
    const control = last.current
    if (!control) return
    // Known before it is gone from the page.
    const sent = control.closest('.composer-send') !== null
    const frame = requestAnimationFrame(() => {
      const { activeElement, body } = document
      const nowhere =
        !activeElement || activeElement === body || activeElement === control
      if (onPage(control) || !nowhere) return
      last.current = null
      const shell = shellRef.current
      // Without a keyboard of its own a field would open one on the screen.
      const writes = sent && window.matchMedia(DESKTOP_POINTER_QUERY).matches
      const next = writes
        ? shell?.querySelector<HTMLElement>('.composer-editor')
        : [...(shell?.querySelectorAll<HTMLElement>(PLUS) ?? [])].find(onPage)
      next?.focus()
    })
    return () => cancelAnimationFrame(frame)
  })
}
