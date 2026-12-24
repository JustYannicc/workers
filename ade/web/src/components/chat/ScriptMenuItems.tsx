import { Play } from '@iii-workers/icons'
import {
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
} from '@/components/ui/DropdownMenu'
import { type ChatScripts, useChatScripts } from '@/hooks/use-chat-scripts'
import { isOpen, isRunning } from '@/lib/script-runs'
import type { Conversation } from '@/types/chat'

/** One entry for each script; one that runs or asks can't be started again. */
export function ScriptItems({
  scripts: { scripts, runs, run: start },
}: {
  scripts: ChatScripts
}) {
  return scripts.map((script) => {
    const run = runs.find((run) => run.scriptId === script.id)
    const running = run !== undefined && isRunning(run)
    return (
      <DropdownMenuItem
        key={script.id}
        disabled={run !== undefined && isOpen(run)}
        onSelect={() => start(script)}
      >
        <Play aria-hidden className="size-4 text-ink-faint" />
        {running ? `${script.name} (running)` : script.name}
      </DropdownMenuItem>
    )
  })
}

/**
 * The scripts of the chat's project, in the menu of its folder: each runs in
 * the chat's folder. Nothing for a project without scripts.
 */
export function ScriptMenuItems({
  conversation,
}: {
  conversation: Pick<Conversation, 'id' | 'projectId' | 'workingDir'>
}) {
  const scripts = useChatScripts(conversation)
  if (!scripts || scripts.scripts.length === 0) return null
  return (
    <>
      <DropdownMenuGroup>
        <DropdownMenuLabel>Run in this folder</DropdownMenuLabel>
        <ScriptItems scripts={scripts} />
      </DropdownMenuGroup>
      <DropdownMenuSeparator />
    </>
  )
}
