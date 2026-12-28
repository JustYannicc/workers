/**
 * The first match somebody can see. A console may keep another copy of the page
 * in the document, out of sight, and its rows have the same ids.
 */
export function onScreen(selector: string): HTMLElement | null {
  const found = document.querySelectorAll<HTMLElement>(selector)
  // jsdom has no layout, and no such method.
  return [...found].find((each) => each.checkVisibility?.() ?? true) ?? null
}
