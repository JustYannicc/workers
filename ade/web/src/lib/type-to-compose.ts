// Copyright (c) 2026 T3 Tools Inc. MIT License, see ade/NOTICE.
// Changed for ADE.

/**
 * A letter or a paste that has no field to go to goes to the chat's composer.
 *
 * It takes only what nobody else wants: the caret is in no field, nothing that
 * takes keys has the focus, no dialog or menu is open, and no shortcut of the
 * page has used the key. A part of the page can keep things for itself:
 *
 * - `data-page-keys="1 2 3"`: while it is shown, these keys are its own,
 *   wherever the focus is (a question card's answers).
 * - `aria-keyshortcuts`: the same, only with the focus in it.
 * - `data-private-entry`: nothing typed or pasted in it goes to a composer (a
 *   card that asks for a secret).
 */
import { composersByUse, requestComposerFocus } from '@/lib/composer-insert'

const FIELDS =
  'input, textarea, select, [contenteditable="true"], [contenteditable="plaintext-only"], [role="textbox"]'
const TAKES_KEYS = [
  'button',
  'a[href]',
  'summary',
  'audio[controls]',
  'video[controls]',
  'iframe',
  '[tabindex]:not([tabindex="-1"])',
  ...[
    'application',
    'button',
    'checkbox',
    'gridcell',
    'menuitem',
    'option',
    'radio',
    'slider',
    'switch',
    'tab',
    'treeitem',
  ].map((role) => `[role="${role}"]`),
].join()
const PRIVATE = '[data-private-entry]'
// Closed ones can stay in the page; only those open or closing count.
const LAYERS =
  '[aria-modal="true"], :is([role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]):is([data-open], [data-ending-style])'

const elements = (event: Event) =>
  event.composedPath().filter((target) => target instanceof Element)

/** Whether the caret is nowhere: a key or a paste that nobody waits for. */
export function goesNowhere(event: Event): boolean {
  if (event.defaultPrevented) return false
  const taken = `${FIELDS}, ${TAKES_KEYS}, ${PRIVATE}`
  if (elements(event).some((element) => element.matches(taken))) return false
  return document.querySelector(LAYERS) === null
}

function isClaimed(event: KeyboardEvent): boolean {
  const key = (event.key === ' ' ? 'Space' : event.key).toUpperCase()
  const names = (value: string | null) =>
    value?.toUpperCase().split(/\s+/).includes(key) ?? false
  return (
    elements(event).some((element) =>
      names(element.getAttribute('aria-keyshortcuts')),
    ) ||
    [...document.querySelectorAll('[data-page-keys]')].some(
      (element) =>
        isShown(element) && names(element.getAttribute('data-page-keys')),
    )
  )
}

function isShown(element: Element): boolean {
  return element.closest('[inert]') === null && element.checkVisibility()
}

/** The field of the composer used last, of those on screen that take text. */
function takeCaret(): HTMLElement | null {
  for (const id of composersByUse()) {
    const field = document.querySelector<HTMLElement>(
      `[data-composer-id="${CSS.escape(id)}"] [contenteditable="true"]`,
    )
    if (!field || !isShown(field)) continue
    requestComposerFocus(id, { atEnd: true })
    return field.contains(document.activeElement) ? field : null
  }
  return null
}

function onKeyDown(event: KeyboardEvent): void {
  if (event.isComposing || event.keyCode === 229) return
  if (event.metaKey || event.ctrlKey || event.altKey) return
  if (!/^.$/u.test(event.key) || !goesNowhere(event) || isClaimed(event)) return
  // The key itself is left alone: with the caret moved, the browser writes it.
  takeCaret()
}

function onPaste(event: ClipboardEvent): void {
  const { clipboardData } = event
  if (!clipboardData || !goesNowhere(event)) return
  if (!clipboardData.getData('text/plain') && clipboardData.files.length === 0)
    return
  const field = takeCaret()
  if (!field) return
  event.preventDefault()
  // The composer knows best what to do with text, pictures and chips.
  field.dispatchEvent(
    new ClipboardEvent('paste', {
      clipboardData,
      bubbles: true,
      cancelable: true,
    }),
  )
}

/**
 * Hear a key behind every other listener of the page, whenever that came: each
 * event puts this one at the end of the line again. Returns the end of it.
 */
export function onLastKeyDown(
  listener: (event: KeyboardEvent) => void,
): () => void {
  const last = () => {
    window.removeEventListener('keydown', listener)
    window.addEventListener('keydown', listener)
  }
  window.addEventListener('keydown', last, true)
  return () => {
    window.removeEventListener('keydown', last, true)
    window.removeEventListener('keydown', listener)
  }
}

/** Listen on this page; returns the end of it. */
export function typeToCompose(): () => void {
  const off = onLastKeyDown(onKeyDown)
  window.addEventListener('paste', onPaste)
  return () => {
    off()
    window.removeEventListener('paste', onPaste)
  }
}
