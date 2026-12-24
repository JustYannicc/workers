import { type ReactNode, useRef } from 'react'
import { useConfirm } from '@/components/ui/ConfirmDialog'
import { useChatSettings } from '@/hooks/use-chat-settings'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import type { CreatedWorktree } from '@/lib/chat-worktree'
import { errText } from '@/lib/errors'
import {
  createMoveWorktree,
  moveQuestion,
  readMoveStart,
} from '@/lib/move-to-worktree'

/**
 * "Move to a new worktree" for a chat that has started. `move` is undefined
 * where it can't be offered: no folder, a chat that works, or a harness or an
 * IDE worker without worktrees.
 */
export function useMoveToWorktree({
  dir,
  enabled,
  onMoved,
  onFailed,
}: {
  dir: string | null | undefined
  enabled: boolean
  /** The chat's next messages run in the worktree made for it. */
  onMoved: (made: CreatedWorktree, from: string) => void
  onFailed: (message: string) => void
}): { move?: () => void; dialog: ReactNode } {
  const settings = useChatSettings(enabled).worktrees
  const known = useChatCapabilities(enabled).worktrees && settings !== null
  const { confirm, dialog } = useConfirm()
  const busy = useRef(false)
  // The folder the chat is in when the worktree is there, not when asked.
  const current = useRef(dir)
  current.current = dir

  const move = async (from: string) => {
    if (busy.current) return
    busy.current = true
    try {
      const start = await readMoveStart(from)
      const question = moveQuestion(start)
      const yes =
        question === null ||
        (await confirm({
          title: 'Move without the changes?',
          description: question,
          confirmLabel: 'Move',
        }))
      if (!yes) return
      const made = await createMoveWorktree(start)
      if (current.current !== from) {
        onFailed(
          `the chat went to another folder meanwhile, so it stays there. The new worktree is ${made.path}.`,
        )
        return
      }
      onMoved(made, from)
    } catch (err) {
      onFailed(
        `could not make a worktree, so the chat stays where it is: ${errText(err)}`,
      )
    } finally {
      busy.current = false
    }
  }
  return {
    ...(enabled && known && dir ? { move: () => void move(dir) } : {}),
    dialog,
  }
}
