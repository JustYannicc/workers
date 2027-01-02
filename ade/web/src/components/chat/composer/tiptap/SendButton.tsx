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
import type { FollowUp } from '@/lib/follow-up'
import { formatBinding, shortcutPlatform } from '@/lib/keybindings/bindings'
import { sendBinding, useSendKey } from '@/lib/send-key'
import { isForSend, sendClicked } from '../../send-clicked'
import { useStopLanded } from '../../use-stop-landed'

interface SendButtonProps {
  /** The chat it sends into. */
  chatId?: string
  streaming: boolean
  stopping: boolean
  hasContent: boolean
  /** With something written, a running turn takes it into its queue. */
  queues: boolean
  /** The person's own send waits until the chat can send. */
  waits: boolean
  disabled: boolean
  onSend: (opposite?: boolean) => void
  onResume?: () => void
  resuming?: boolean
  followUp?: FollowUp
  onStop: () => void
}

/** One round button: Stop while a turn runs, Send once there is something to send. */
export function SendButton({
  chatId,
  streaming,
  stopping,
  hasContent,
  queues,
  waits,
  disabled,
  onSend,
  onResume,
  resuming,
  followUp,
  onStop,
}: SendButtonProps) {
  const sendKey = useSendKey()
  const resumable = !!onResume && !streaming
  const resume = resumable && !hasContent
  const { stopClicked, isForStop } = useStopLanded({
    running: streaming,
    resumable,
    hasText: hasContent,
  })
  if (streaming && !(queues && hasContent)) {
    return (
      <Action
        label={stopping ? 'stopping' : 'stop generating'}
        tooltip={stopping ? 'Stopping' : 'Stop generating'}
        variant="destructive"
        disabled={stopping}
        onClick={(event) => {
          if (isForSend(event, chatId)) return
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
    )
  }
  const platform = shortcutPlatform()
  const keys = formatBinding(sendBinding(sendKey), platform).join(
    platform === 'mac' ? '' : '+',
  )
  const label = resume
    ? 'Resume'
    : !streaming
      ? 'Send message'
      : followUp === 'steer'
        ? 'Send into the running turn'
        : 'Queue message'
  const busy = waits || (resume && resuming)
  return (
    <Action
      label={waits ? 'waiting to send' : label.toLowerCase()}
      tooltip={
        waits
          ? 'Goes out as soon as the chat can send'
          : resume ? label : `${label} · ${keys}`
      }
      busy={busy}
      variant={hasContent ? 'default' : 'secondary'}
      disabled={disabled || !!(resume && resuming)}
      onClick={(event) => {
        if (isForStop(resume)) return
        sendClicked(event, chatId)
        if (resume) onResume()
        else onSend(!!followUp && (event.metaKey || event.ctrlKey))
      }}
    >
      {busy ? (
        <Loader2 aria-hidden className="animate-spin" />
      ) : streaming ? (
        <ListPlus aria-hidden />
      ) : (
        <ArrowUp aria-hidden />
      )}
    </Action>
  )
}

function Action({
  label,
  tooltip,
  variant,
  disabled,
  busy,
  onClick,
  children,
}: {
  label: string
  tooltip: string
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
            disabled={disabled}
            aria-busy={busy || undefined}
            onClick={onClick}
          >
            {children}
          </Button>
        }
      />
      <TooltipContent side="top">{tooltip}</TooltipContent>
    </Tooltip>
  )
}
