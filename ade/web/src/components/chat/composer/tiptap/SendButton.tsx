// Copyright (c) 2026 T3 Tools Inc. MIT License, see ade/NOTICE.
// Changed for ADE.

import { ArrowUp, ListPlus, Loader2, Square } from '@iii-workers/icons'
import type { MouseEvent, ReactNode } from 'react'
import { Button } from '@/components/shadcn/button'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/shadcn/tooltip'
import { type FollowUp, oppositeBinding } from '@/lib/follow-up'
import { formatBinding, shortcutPlatform } from '@/lib/keybindings/bindings'
import { sendBinding, useSendKey } from '@/lib/send-key'
import { ResumeGlyph } from '../../ChatGlyphs'
import { SendLockLatch, SendLockStrike } from '../send-lock/SendLockLatch'
import type { SendLock } from '../send-lock/use-send-lock'
import { useStopLanded } from '../../use-stop-landed'

interface SendButtonProps {
  streaming: boolean
  stopping: boolean
  hasContent: boolean
  /** With something written, a running turn takes it into its queue. */
  queues: boolean
  /** The history is compacted first (`send.compactBeforeSend`). */
  compacts: boolean
  disabled: boolean
  /** The person's own send waits until the chat can send. */
  waits: boolean
  lock?: SendLock
  /** What a message sent now does with the running turn, where it has a choice. */
  followUp?: FollowUp
  /** `opposite` of that setting: the button was pressed with ⌘ or Ctrl. */
  onSend: (opposite: boolean) => void
  onStop: () => void
  /** With nothing written, the button goes on where the chat stopped. */
  onResume?: () => void
  resuming?: boolean
}

/** One round button: Stop while a turn runs, Send once there is something to send. */
export function SendButton({
  streaming,
  stopping,
  hasContent,
  queues,
  compacts,
  disabled,
  waits,
  lock,
  followUp,
  onSend,
  onStop,
  onResume,
  resuming = false,
}: SendButtonProps) {
  const sendKey = useSendKey()
  const resumable = !!onResume && !streaming
  const showResume = resumable && !hasContent
  const { stopClicked, isForStop } = useStopLanded({
    running: streaming,
    resumable,
    hasText: hasContent,
  })
  if (streaming && !(queues && hasContent)) {
    return (
      <SendLockLatch lock={lock} sends={false}>
        <Action
          label={stopping ? 'stopping' : 'stop generating'}
          tooltip={stopping ? 'Stopping' : 'Stop generating'}
          variant="destructive"
          disabled={stopping}
          onClick={() => {
            stopClicked()
            onStop()
          }}
        >
          {stopping ? (
            <Loader2 aria-hidden className="animate-spin" />
          ) : (
            <Square aria-hidden className="fill-current" />
          )}
        </Action>
      </SendLockLatch>
    )
  }
  const platform = shortcutPlatform()
  const spelled = (binding: string) =>
    formatBinding(binding, platform).join(platform === 'mac' ? '' : '+')
  const steers = streaming && followUp === 'steer'
  const label = streaming
    ? steers
      ? 'Send into the running turn'
      : 'Queue message'
    : compacts
      ? 'Compact and send'
      : 'Send message'
  return (
    <SendLockLatch lock={lock}>
      <Action
        label={
          lock?.on
            ? 'sending is locked'
            : waits ? 'waiting to send' : showResume
              ? 'resume'
              : steers
                ? 'steer message'
                : label.toLowerCase()
        }
        tooltip={
          waits ? 'Goes out as soon as the chat can send' : showResume
            ? 'Resume'
            : `${label} · ${spelled(sendBinding(sendKey))}`
        }
        tooltipMore={
          !waits && !showResume && followUp
            ? `${steers ? 'Queue it' : 'Steer'} · ${spelled(oppositeBinding(sendKey))}`
            : undefined
        }
        variant={showResume || hasContent ? 'default' : 'secondary'}
        disabled={
          disabled || lock?.on === true || (resuming && !hasContent)
        }
        busy={waits}
        onClick={(event) => {
          if (isForStop(showResume)) return
          if (showResume) onResume?.()
          else onSend(!!followUp && (event.metaKey || event.ctrlKey))
        }}
      >
        {waits || (resuming && !hasContent) ? (
          <Loader2 aria-hidden className="animate-spin" />
        ) : showResume ? (
          <ResumeGlyph />
        ) : streaming ? (
          <ListPlus aria-hidden />
        ) : (
          <ArrowUp aria-hidden />
        )}
        <SendLockStrike />
      </Action>
    </SendLockLatch>
  )
}

function Action({
  label,
  tooltip,
  tooltipMore,
  variant,
  disabled,
  busy,
  onClick,
  children,
}: {
  label: string
  tooltip: string
  tooltipMore?: string
  variant: 'default' | 'secondary' | 'destructive'
  disabled: boolean
  busy?: boolean
  onClick: (event: MouseEvent) => void
  children: ReactNode
}) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            variant={variant}
            size="icon-round"
            aria-label={label}
            aria-busy={busy || undefined}
            disabled={disabled}
            onClick={onClick}
          >
            {children}
          </Button>
        }
      />
      <TooltipContent side="top">
        {tooltip}
        {tooltipMore ? (
          <span className="block text-ink-faint">{tooltipMore}</span>
        ) : null}
      </TooltipContent>
    </Tooltip>
  )
}
