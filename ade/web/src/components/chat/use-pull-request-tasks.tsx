/**
 * "Fix" and "Resolve": the task goes into this chat's composer, or into a new
 * chat's, for the person to read and to send.
 */
import { type ReactNode, useState } from 'react'
import type { GhRunner, PullRequestRow } from '@/lib/chat-aside'
import { useKnownChatCapabilities } from '@/lib/chat-capabilities'
import {
  fixChecksTask,
  readFailedChecks,
  resolveConflictsTask,
} from '@/lib/pull-request-task'
import { SideChatToast } from './side-chats'

export function usePullRequestTasks({
  withGh,
  onAskAgent,
  onNewChatWith,
}: {
  withGh: () => Promise<GhRunner | null>
  onAskAgent?: (text: string, send: boolean) => void
  onNewChatWith?: (text: string) => void
}): {
  write: (
    pr: PullRequestRow,
    kind: 'fix' | 'resolve',
    newChat?: boolean,
  ) => Promise<void>
  notice: ReactNode
} {
  const { failedLog } = useKnownChatCapabilities()
  const [said, setSaid] = useState(0)

  const write = async (
    pr: PullRequestRow,
    kind: 'fix' | 'resolve',
    newChat = false,
  ) => {
    let task: string
    if (kind === 'resolve') task = resolveConflictsTask(pr, newChat)
    else {
      const gh = await withGh()
      const checks = gh && (await readFailedChecks(gh, pr, failedLog))
      task = fixChecksTask(pr, checks, newChat)
    }
    if (newChat) {
      onNewChatWith?.(task)
      return
    }
    onAskAgent?.(task, false)
    setSaid((seq) => seq + 1)
  }

  return {
    write,
    notice: (
      <SideChatToast
        toast={
          said > 0
            ? { seq: said, text: "It's in the composer. Read it, then send." }
            : null
        }
        onDismiss={() => setSaid(0)}
      />
    ),
  }
}
