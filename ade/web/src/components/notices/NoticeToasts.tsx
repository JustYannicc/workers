/**
 * The toasts of the chat notices. From T3 Code
 * (apps/web/src/components/ThreadNotificationCoordinator.tsx at 72387102edd).
 * Copyright (c) 2026 T3 Tools Inc., MIT: see ade/NOTICE.
 *
 * Changed for iii: which ones are up is decided in `lib/notices`, this only
 * draws them; the words say no more than what happened, and the chat's name
 * where the person asked for it.
 */
import {
  CircleAlert,
  CircleCheck,
  MessageCircleQuestionMark,
} from '@iii-workers/icons'
import {
  type ReactNode,
  useEffect,
  useEffectEvent,
  useRef,
  useSyncExternalStore,
} from 'react'
import { toastManager } from '@/components/ui/Toast'
import type { NoticeDesk } from '@/lib/notices/desk'
import { noticeKey } from '@/lib/notices/dismissed'
import type { Notice, NoticeKind } from '@/lib/notices/harness'
import { noticeTitle } from '@/lib/notices/words'

/** "Done" goes by itself; the rest stays until it is settled or closed. */
export const DONE_TOAST_MS = 5_000

const ICON: Record<NoticeKind, ReactNode> = {
  done: <CircleCheck aria-hidden className="size-4 text-ok" />,
  'needs-you': (
    <MessageCircleQuestionMark aria-hidden className="size-4 text-warn" />
  ),
  limit: <CircleAlert aria-hidden className="size-4 text-warn" />,
  failed: <CircleAlert aria-hidden className="size-4 text-alert" />,
}

export function NoticeToasts({
  desk,
  name,
}: {
  desk: NoticeDesk
  name: (notice: Notice) => string | undefined
}) {
  const notices = useSyncExternalStore(desk.subscribe, desk.toasts)
  /** What is up here, by the toast's id. */
  const up = useRef(new Map<string, Notice>())

  const add = useEffectEvent((id: string, notice: Notice) => {
    toastManager.add({
      // The same chat's next notice takes the place of its last one.
      id,
      timeout: 0,
      priority: notice.kind === 'done' ? 'low' : 'high',
      title: noticeTitle(notice),
      description: name(notice) ?? '',
      data: {
        leadingIcon: ICON[notice.kind],
        dismissAfterVisibleMs:
          notice.kind === 'done' ? DONE_TOAST_MS : undefined,
        onDrawn: () => desk.drawn(notice),
      },
      // Closed by the person or by its time, not because it went.
      onClose: () => {
        if (up.current.get(id) === notice) desk.dismiss(notice)
      },
      // Several chats are in the list beside it already.
      actionProps: notice.chats
        ? { children: '' }
        : { children: 'Open chat', onClick: () => desk.open(notice) },
    })
  })

  useEffect(() => {
    const next = new Map(notices.map((notice) => [toastId(notice), notice]))
    for (const id of [...up.current.keys()]) {
      if (next.has(id)) continue
      up.current.delete(id)
      toastManager.close(id)
    }
    for (const [id, notice] of next) {
      const was = up.current.get(id)
      if (was && noticeKey(was) === noticeKey(notice)) continue
      up.current.set(id, notice)
      add(id, notice)
    }
  }, [notices])

  useEffect(() => {
    const shown = up.current
    return () => {
      const ids = [...shown.keys()]
      shown.clear()
      for (const id of ids) toastManager.close(id)
    }
  }, [])

  return null
}

const toastId = ({ id }: Notice) => `notice:${id}`
