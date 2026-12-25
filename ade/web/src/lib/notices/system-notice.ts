/**
 * The operating system's notices. From T3 Code
 * (apps/web/src/components/ThreadNotificationCoordinator.tsx and
 * threadNotifications.ts at 72387102edd). Copyright (c) 2026 T3 Tools Inc.,
 * MIT: see ade/NOTICE.
 *
 * Changed for iii: a browser only, so no badge; every notice has a tag of its
 * own (the window that closes the older one may not be the one that shows the
 * newer); what needs the person stays until it is settled.
 */

import type { Notice } from './harness'

const TAG_HASH_OFFSET_BASIS = 0xcbf29ce484222325n
const TAG_HASH_PRIME = 0x100000001b3n
const TAG_HASH_MASK = 0xffffffffffffffffn

/** Windows drops notices with a long tag. */
function noticeTag({ id, revision }: Notice): string {
  const key = `${id}:${revision}`
  let hash = TAG_HASH_OFFSET_BASIS
  for (let index = 0; index < key.length; index += 1) {
    hash ^= BigInt(key.charCodeAt(index))
    hash = (hash * TAG_HASH_PRIME) & TAG_HASH_MASK
  }
  return hash.toString(16).padStart(16, '0')
}

export class SystemNotices {
  private readonly up = new Map<
    string,
    { notice: Notice; notification: Notification }
  >()

  /** `false` where the browser won't. */
  show(
    notice: Notice,
    title: string,
    body: string | undefined,
    on: { shown: () => void; click: () => void },
  ): boolean {
    this.close(notice.id)
    try {
      const windows = /win/i.test(navigator.platform)
      const notification = new Notification(title, {
        ...(body ? { body } : {}),
        tag: noticeTag(notice),
        silent: true,
        // Windows drops clicks after a toast moves into Notification Center.
        requireInteraction: notice.kind !== 'done' || windows,
      })
      this.up.set(notice.id, { notice, notification })
      notification.addEventListener('show', on.shown)
      notification.addEventListener('close', () => {
        if (this.up.get(notice.id)?.notification === notification)
          this.up.delete(notice.id)
      })
      notification.addEventListener('click', () => {
        this.close(notice.id)
        on.click()
      })
      return true
    } catch {
      // Some browsers expose Notification but reject desktop presentation.
      return false
    }
  }

  isUp(id: string): boolean {
    return this.up.has(id)
  }

  close(id: string): void {
    const entry = this.up.get(id)
    this.up.delete(id)
    entry?.notification.close()
  }

  /** Closes them all and answers which were up. */
  closeAll(): Notice[] {
    const notices = [...this.up.values()].map(({ notice }) => notice)
    for (const { id } of notices) this.close(id)
    return notices
  }
}
