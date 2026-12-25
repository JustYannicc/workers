/**
 * Whether this browser lets the page show system notices. Kept current,
 * because it can be taken away in the browser's own settings at any time.
 */

import { useSyncExternalStore } from 'react'

export type NoticePermission = NotificationPermission | 'unsupported'

export function getNoticePermission(): NoticePermission {
  if (typeof Notification === 'undefined' || !window.isSecureContext)
    return 'unsupported'
  return Notification.permission
}

/** Some browsers answer only through the old callback, some throw. */
export async function requestNoticePermission(): Promise<NoticePermission> {
  if (getNoticePermission() === 'unsupported') return 'unsupported'
  try {
    await Notification.requestPermission()
  } catch {
    return 'unsupported'
  } finally {
    for (const listener of listeners) listener()
  }
  return getNoticePermission()
}

const listeners = new Set<() => void>()

export function subscribeNoticePermission(listener: () => void): () => void {
  let status: PermissionStatus | undefined
  let over = false
  listeners.add(listener)
  // Not every browser says so by itself: look again when the person is back.
  window.addEventListener('focus', listener)
  try {
    void navigator.permissions
      ?.query({ name: 'notifications' })
      .then((found) => {
        if (over) return
        status = found
        status.addEventListener('change', listener)
      })
      .catch(() => {})
  } catch {
    // Not a name this browser can be asked about.
  }
  return () => {
    over = true
    listeners.delete(listener)
    window.removeEventListener('focus', listener)
    status?.removeEventListener('change', listener)
  }
}

export function useNoticePermission(): NoticePermission {
  return useSyncExternalStore(
    subscribeNoticePermission,
    getNoticePermission,
    () => 'unsupported' as const,
  )
}
