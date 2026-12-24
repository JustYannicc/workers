// The button and its words are T3 Code's (AssistantForkButton in
// TimelineAssistantRows.tsx). Copyright (c) 2026 T3 Tools Inc., MIT.
import { GitFork } from '@iii-workers/icons'
import { useContext, useState } from 'react'
import { ChatMenuItem } from '@/components/ui/ChatMenu'
import { IconButton } from '@/components/ui/IconButton'
import { ForkContext } from './fork-links'

/** The fork of the reply `entryId`, or `null` where a chat can't be forked. */
function useForkHere(entryId: string) {
  const fork = useContext(ForkContext)?.fork
  const [busy, setBusy] = useState(false)
  if (!fork) return null
  return {
    busy,
    run: () => {
      if (busy) return
      setBusy(true)
      void fork(entryId).finally(() => setBusy(false))
    },
  }
}

/** Beside Copy on wide screens; on phones it is in the menu. */
export function ForkReplyButton({ entryId }: { entryId: string }) {
  const here = useForkHere(entryId)
  if (!here) return null
  return (
    <IconButton
      label="Fork from this response"
      tooltipSide="top"
      size="sm"
      data-message-action="fork"
      className="relative max-sm:hidden"
      disabled={here.busy}
      onClick={here.run}
    >
      <GitFork
        className={
          here.busy
            ? 'size-4 shrink-0 motion-safe:animate-pulse'
            : 'size-4 shrink-0'
        }
        aria-hidden
      />
    </IconButton>
  )
}

export function ForkReplyMenuItem({ entryId }: { entryId: string }) {
  const here = useForkHere(entryId)
  if (!here) return null
  return (
    <ChatMenuItem className="sm:hidden" onClick={here.run}>
      <GitFork aria-hidden />
      Fork from this response
    </ChatMenuItem>
  )
}
