import { useEffect, useState } from 'react'

type ObserverClass = new (
  callback: (entries: readonly { isIntersecting: boolean }[]) => void,
) => { observe(el: Element): void; disconnect(): void }

const observerClass = () =>
  (globalThis as { IntersectionObserver?: ObserverClass }).IntersectionObserver

/** Tells `changed` whether any of `el` is in view, now and whenever that
 * changes; true where it cannot be known. Returns what ends it. */
export function watchInView(
  el: Element,
  changed: (inView: boolean) => void,
  Observer: ObserverClass | undefined = observerClass(),
): () => void {
  if (!Observer) {
    changed(true)
    return () => {}
  }
  const observer = new Observer((entries) => {
    const last = entries[entries.length - 1]
    if (last) changed(last.isIntersecting)
  })
  observer.observe(el)
  return () => observer.disconnect()
}

/**
 * Whether a person can see this page. The console says so (`visible`) for a
 * page kept behind another pane tab, and older ones say nothing; a column
 * that a phone or a scrolled workspace holds off the screen is measured.
 */
export function useOnScreen(el: Element | null, visible = true): boolean {
  const [inView, setInView] = useState(false)
  useEffect(() => {
    if (!el) return
    return watchInView(el, setInView)
  }, [el])
  return visible && inView
}
