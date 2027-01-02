import type * as React from 'react'

export type StyledPart<T extends React.ElementType> = Omit<
  React.ComponentProps<T>,
  'className' | 'children'
> & { className?: string; children?: React.ReactNode }

export type FocusTarget =
  | boolean
  | React.RefObject<HTMLElement | null>
  | (() => HTMLElement | null | undefined | boolean)

export function focusTarget(target?: FocusTarget) {
  if (target === undefined || target === true) return undefined
  if (target === false) return 'none' as const
  return () => {
    const element = typeof target === 'function' ? target() : target.current
    return typeof element === 'boolean' ? undefined : element
  }
}

/**
 * A modal popup takes the press beside it, so the button or field under that
 * press never gets the focus. UI SDK leaves the focus to it all the same, and
 * then nothing has it.
 */
export function keepFocus(
  {
    trigger,
    finalFocus,
  }: { trigger: HTMLElement | null; finalFocus?: unknown },
  { event, reason }: { event?: Event | null; reason: string },
) {
  if (reason !== 'outside-press' || finalFocus === false) return
  const look = () =>
    setTimeout(() => {
      const active = document.activeElement
      const lost =
        !active ||
        active === document.body ||
        active.closest('[popover][data-closed]')
      if (!lost) return
      const given =
        finalFocus &&
        typeof finalFocus === 'object' &&
        'current' in finalFocus &&
        finalFocus.current instanceof HTMLElement
          ? finalFocus.current
          : null
      ;(given ?? trigger)?.focus({ preventScroll: true })
    })
  // The browser moves the focus between the press and its end.
  if (event?.type !== 'pointerdown') look()
  else window.addEventListener('pointerup', look, { once: true, capture: true })
}
