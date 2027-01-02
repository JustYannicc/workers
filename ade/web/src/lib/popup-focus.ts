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
