import { useSyncExternalStore } from 'react'

/**
 * Whether a chat opens at the person's last message, with the reply below it,
 * instead of at its end. Per browser, like the send key; off by default. A
 * chat left in the middle opens there either way.
 */
const KEY = 'iii-open-chats-at-your-message'
const CHANGE_EVENT = 'iii:open-chats-at-your-message'

export function readOpenAtYourMessage(): boolean {
  try {
    return localStorage.getItem(KEY) === 'true'
  } catch {
    return false
  }
}

export function saveOpenAtYourMessage(on: boolean): void {
  try {
    if (on) localStorage.setItem(KEY, 'true')
    else localStorage.removeItem(KEY)
  } catch {
    // Storage blocked: chats open at their end.
  }
  window.dispatchEvent(new Event(CHANGE_EVENT))
}

export function useOpenAtYourMessage(): boolean {
  return useSyncExternalStore(
    (onChange) => {
      window.addEventListener('storage', onChange)
      window.addEventListener(CHANGE_EVENT, onChange)
      return () => {
        window.removeEventListener('storage', onChange)
        window.removeEventListener(CHANGE_EVENT, onChange)
      }
    },
    readOpenAtYourMessage,
    () => false,
  )
}
