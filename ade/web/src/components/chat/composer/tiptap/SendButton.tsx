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

interface SendButtonProps {
  streaming: boolean
  stopping: boolean
  hasContent: boolean
  /** With something written, a running turn takes it into its queue. */
  queues: boolean
  /** What it does by the person's setting, when there is a choice. */
  followUp?: FollowUp
  disabled: boolean
  onSend: (opposite: boolean) => void
  onStop: () => void
}

/** One round button: Stop while a turn runs, Send once there is something to send. */
export function SendButton({
  streaming,
  stopping,
  hasContent,
  queues,
  followUp,
  disabled,
  onSend,
  onStop,
}: SendButtonProps) {
  const sendKey = useSendKey()
  if (streaming && !(queues && hasContent)) {
    return (
      <Action
        label={stopping ? 'stopping' : 'stop generating'}
        tooltip={stopping ? 'Stopping' : 'Stop generating'}
        variant="destructive"
        disabled={stopping}
        onClick={onStop}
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
  const keys = (binding: string) =>
    formatBinding(binding, platform).join(platform === 'mac' ? '' : '+')
  const steers = streaming && followUp === 'steer'
  const label = !streaming
    ? 'Send message'
    : steers
      ? 'Send into the running turn'
      : 'Queue message'
  return (
    <Action
      label={
        !streaming ? 'send message' : steers ? 'steer message' : 'queue message'
      }
      tooltip={
        <>
          {label} · {keys(sendBinding(sendKey))}
          {followUp ? (
            <span className="block text-ink-faint">
              {steers ? 'Queue it' : 'Steer'} · {keys(oppositeBinding(sendKey))}
            </span>
          ) : null}
        </>
      }
      variant={hasContent ? 'default' : 'secondary'}
      disabled={disabled}
      onClick={(event) =>
        onSend(!!followUp && (event.metaKey || event.ctrlKey))
      }
    >
      {streaming && !steers ? (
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
  onClick,
  children,
}: {
  label: string
  tooltip: ReactNode
  variant: 'default' | 'secondary' | 'destructive'
  disabled: boolean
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
