import { type IconProps, Lock } from '@iii-workers/icons'
import { type ComponentType, useState } from 'react'
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@/components/shadcn/popover'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/shadcn/tooltip'
import { cn } from '@/lib/utils'

/**
 * A side chat's model, in the composer where the model picker would be
 * (chat-projects §2.3.2): a lock, "Claude Opus 5.5 · High", no chevron. A
 * tap says why it cannot change instead of opening a picker. Also a
 * permission mode this console may not change: with an `icon` of its own the
 * lock stands where a picker has its chevron. In a narrow row only the word
 * goes, so it still doesn't look like a picker, and a tooltip has the reason.
 */
export function LockedModelLabel({
  label,
  name,
  icon: Icon,
  hint,
  onOpen,
  className,
}: {
  label: string
  /** What the label is the value of, for its accessible name. */
  name?: string
  icon?: ComponentType<IconProps>
  hint: string
  /** The hint is shown. */
  onOpen?: () => void
  className?: string
}) {
  const [open, setOpen] = useState(false)
  const trigger = (
    <PopoverTrigger
      data-locked-model=""
      aria-label={`${name ? `${name}: ` : ''}${label}, locked`}
      className={cn(
        'flex h-8 min-w-0 items-center gap-1.5 rounded-md px-2 font-inter text-xs text-ink-faint hover:bg-surface-hover hover:text-ink focus-visible:outline-none focus-visible:ring-3 focus-visible:ring-ring/50 pointer-coarse:h-11',
        className,
      )}
    >
      {Icon ? (
        <Icon aria-hidden className="size-4 shrink-0" />
      ) : (
        <Lock aria-hidden className="size-4 shrink-0" />
      )}
      <span
        data-slot={Icon ? 'select-label' : undefined}
        className="min-w-0 truncate"
      >
        {label}
      </span>
      {Icon ? <Lock aria-hidden className="size-4 shrink-0" /> : null}
    </PopoverTrigger>
  )
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next)
        if (next) onOpen?.()
      }}
    >
      {Icon ? (
        // Not both with the same words.
        <Tooltip disabled={open}>
          <TooltipTrigger render={trigger} />
          <TooltipContent side="top">{hint}</TooltipContent>
        </Tooltip>
      ) : (
        trigger
      )}
      <PopoverContent
        side="top"
        align="start"
        data-locked-model-hint=""
        className="w-64 text-sm"
      >
        {hint}
      </PopoverContent>
    </Popover>
  )
}
