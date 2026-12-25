/*
 * From T3 Code (`apps/web/src/components/chat/TimelineSystemDivider.tsx`, with
 * the row it draws from `WorkLog.tsx`). Changed here: the console's colours
 * and icon sizes; the line opens, as a real button over its details; a note
 * under the line that shows without opening it.
 * Copyright (c) 2026 T3 Tools Inc. MIT License, see `ade/NOTICE`.
 */
import { ChevronDown, ChevronRight, type LucideIcon } from '@iii-workers/icons'
import { type ReactNode, useId, useState } from 'react'
import { Pressable } from '@/components/ui/Pressable'
import { cn } from '@/lib/utils'

/**
 * A line about the chat itself, between its messages. Its button is named by
 * what the line says, so `label` and `detail` hold text a screen reader can
 * read in order.
 */
export function TimelineSystemDivider({
  label,
  detail,
  note,
  tone = 'neutral',
  icon: Icon,
  children,
}: {
  label: string
  detail: ReactNode
  /** Shows under the line whether it is open or not. */
  note?: ReactNode
  tone?: 'neutral' | 'danger'
  icon: LucideIcon
  /** What the line opens to. */
  children: ReactNode
}) {
  const [open, setOpen] = useState(false)
  const detailsId = useId()
  const danger = tone === 'danger'
  const Chevron = open ? ChevronDown : ChevronRight
  return (
    <div className="py-1 font-sans">
      <Pressable
        aria-expanded={open}
        aria-controls={detailsId}
        onClick={() => setOpen((value) => !value)}
        className="group/timeline-row relative flex w-full min-w-0 cursor-pointer items-start gap-1.5 rounded-md px-0.5 py-0.5 text-left text-sm leading-relaxed text-ink-faint transition-colors select-none pointer-coarse:min-h-11"
      >
        <span
          className={cn(
            'flex h-6 min-w-6 shrink-0 items-center justify-center',
            danger ? 'text-alert' : 'text-ink-faint',
          )}
        >
          <Icon aria-hidden className="block size-4 shrink-0" />
        </span>
        <span
          className={cn(
            'flex min-w-0 flex-1 flex-wrap items-center gap-x-1.5 wrap-anywhere',
            danger ? 'text-alert' : 'group-hover/timeline-row:text-ink',
          )}
        >
          <span className="max-w-full shrink-0">{label}</span>
          <span className="inline-flex min-w-0 items-center text-ink-faint">
            {detail}
          </span>
        </span>
        <span className="flex h-6 shrink-0 items-center">
          <Chevron aria-hidden className="size-4 shrink-0 text-ink-ghost" />
        </span>
      </Pressable>
      {note ? (
        <p className="ms-8 pe-6 text-sm leading-relaxed text-pretty wrap-anywhere text-ink-faint">
          {note}
        </p>
      ) : null}
      <div id={detailsId} hidden={!open} className="ms-8 pt-1 pb-2">
        {open ? children : null}
      </div>
    </div>
  )
}
