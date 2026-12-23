/**
 * Which sessions the live preview shows, in stacking order (last = front),
 * shared between the overlay (which subscribes) and the surfaces that
 * take a card over (the expand control, which hides it). A tab the user
 * opened themselves never gets a card: its start event carries
 * `preview: false`, so the overlay skips it in every console window.
 *
 * A browser page on screen is the live view: while one is, no card floats
 * beside it, whatever opened the page, and the tab it shows loses its card
 * for good, as if the card itself had been expanded.
 */

import type { Host } from '@iii-dev/console-ui'

const NONE: readonly string[] = []

let order: readonly string[] = []
/** The browser pages on screen, each with the tab it shows. */
const pages = new Map<symbol, string | null>()
const listeners = new Set<() => void>()

function notify() {
  for (const listener of [...listeners]) listener()
}

function set(next: readonly string[]) {
  order = next
  notify()
}

export function subscribeBrowserOverlay(listener: () => void): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

/** Sessions on the deck, back to front. Empty for no overlay. */
export function browserOverlaySessions(): readonly string[] {
  return pages.size > 0 ? NONE : order
}

/**
 * A browser page is on screen, showing this tab (null for none). Returns
 * what to call when the page goes away or shows another tab.
 */
export function browserPageShows(sessionId: string | null): () => void {
  const page = Symbol('browser page')
  pages.set(page, sessionId)
  if (sessionId) order = order.filter((id) => id !== sessionId)
  notify()
  return () => {
    if (pages.delete(page)) notify()
  }
}

/** A session started, or waits for the person: it lands on top. */
export function showBrowserOverlay(sessionId: string): void {
  if ([...pages.values()].includes(sessionId)) return
  if (order[order.length - 1] === sessionId) return
  set([...order.filter((id) => id !== sessionId), sessionId])
}

/** The user picked a card from the deck: it comes to the front. */
export function bringBrowserOverlayToFront(sessionId: string): void {
  if (!order.includes(sessionId)) return
  showBrowserOverlay(sessionId)
}

/** Drop the card for this session (hidden, expanded, or stopped). */
export function hideBrowserOverlay(sessionId: string): void {
  if (order.includes(sessionId)) set(order.filter((id) => id !== sessionId))
}

/**
 * Open the browser page on a session, the one explicit way in: the card
 * for it goes away since the page now shows it.
 */
export function openBrowserPane(host: Host, sessionId: string): void {
  hideBrowserOverlay(sessionId)
  host.panels?.open({ pageId: 'browser', context: { sessionId } })
}

/**
 * The browser page in a workspace tab of its own, showing this session. The
 * tab is the console's (`ade::workspace::open`, `new-tab`); the context
 * goes through the page registry once the tab is up, which is a round trip
 * away, so the page reads the front session meanwhile.
 */
export function openBrowserWindow(host: Host, sessionId: string): void {
  hideBrowserOverlay(sessionId)
  void host.iii
    .call('ade::workspace::open', { screen: 'ext:browser', placement: 'new-tab' })
    .then(() => host.panels?.open({ pageId: 'browser', context: { sessionId } }))
    .catch(() => host.panels?.open({ pageId: 'browser', context: { sessionId } }))
}

/** Test seam. */
export function resetBrowserOverlayStore(): void {
  order = []
  pages.clear()
}
