import { TOP_LEVEL_ROW_SELECTOR } from './transcript-window'

/** Where a held call is answered: its buttons, or the link that stands there. */
export const WAITING_CALL = '[data-approval-actions], [data-answer-at]'

/**
 * The held call a keyboard command answers: the one in the focused card, else in
 * the row or batch around it, else in the chat. Where there are several, that is
 * a choice the keyboard must not make. A call with a link counts too, though
 * it has no button to press: the command must not go to another call instead.
 */
export function waitingCallFor(
  view: Element,
  focused: Element | null,
): Element | null {
  const at = focused && view.contains(focused) ? focused : null
  for (const scope of [
    at?.closest('[data-message-id]'),
    at?.closest('[data-message-row]'),
    at?.closest(TOP_LEVEL_ROW_SELECTOR),
    view,
  ]) {
    const waiting = scope?.querySelectorAll(WAITING_CALL) ?? []
    if (waiting.length > 0) return waiting.length === 1 ? waiting[0] : null
  }
  return null
}
