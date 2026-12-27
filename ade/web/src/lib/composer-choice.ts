import { useSyncExternalStore } from 'react'

/**
 * Which composer the chat uses: `classic`, or `rich`, the TipTap one that is
 * being tried. Per browser, like the send key. A build can start people on
 * the new one with `VITE_ADE_COMPOSER=rich`, on a computer: a phone or tablet
 * used by touch alone starts on `classic`. A choice made here wins.
 */
export type ComposerChoice = 'classic' | 'rich'

const KEY = 'iii-composer'
const CHANGE_EVENT = 'iii:composer'

/**
 * No mouse or trackpad, only fingers. Some phones report their pen as a mouse,
 * so a touch screen as small as a phone's counts as well.
 */
function isTouchOnly(): boolean {
  const matches = (query: string) => window.matchMedia?.(query).matches ?? false
  if (!matches('(pointer: coarse)')) return false
  const { width, height } = window.screen
  return !matches('(any-pointer: fine)') || Math.min(width, height) < 600
}

// Read once: plugging in a mouse must not swap the box under a draft.
export const DEFAULT_COMPOSER: ComposerChoice =
  import.meta.env.VITE_ADE_COMPOSER === 'rich' && !isTouchOnly()
    ? 'rich'
    : 'classic'

export function loadComposerChoice(): ComposerChoice {
  try {
    const stored = localStorage.getItem(KEY)
    return stored === 'classic' || stored === 'rich' ? stored : DEFAULT_COMPOSER
  } catch {
    return DEFAULT_COMPOSER
  }
}

export function saveComposerChoice(choice: ComposerChoice): void {
  try {
    localStorage.setItem(KEY, choice)
  } catch {
    // Not remembered: the next read answers the default again.
  }
  window.dispatchEvent(new Event(CHANGE_EVENT))
}

function subscribe(onChange: () => void): () => void {
  const onStorage = (event: StorageEvent) => {
    if (event.key === KEY) onChange()
  }
  window.addEventListener(CHANGE_EVENT, onChange)
  window.addEventListener('storage', onStorage)
  return () => {
    window.removeEventListener(CHANGE_EVENT, onChange)
    window.removeEventListener('storage', onStorage)
  }
}

export function useComposerChoice(): ComposerChoice {
  return useSyncExternalStore(
    subscribe,
    loadComposerChoice,
    () => DEFAULT_COMPOSER,
  )
}
