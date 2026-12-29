/**
 * "Move to a new worktree" for the chats of a pane. It lives beside the chat's
 * view, not in it: making the worktree can take minutes, and the person may
 * look at another chat meanwhile.
 */
import { useEffect, useRef } from 'react'
import { useConfirm } from '@/components/ui/ConfirmDialog'
import type { useConversations } from '@/hooks/use-conversations'
import type { ChatProject } from '@/lib/backend/projects'
import { isChatArchived } from '@/lib/chat-list-arrangement'
import { makeSystemNotice, makeWorkingDirNotice } from '@/lib/chat-notices'
import { syncEditorWorkspace } from '@/lib/editor-sync'
import { errText } from '@/lib/errors'
import { type MovedChat, moveToWorktree } from '@/lib/move-to-worktree'
import { setUpWorktree } from '@/lib/setup-script'
import { onMoveChatRequest } from './move-chat-request'

type Store = ReturnType<typeof useConversations>

export interface MoveChatHostProps {
  chats: readonly (MovedChat & { title: string })[]
  /** Null while they are not known. */
  projects: readonly ChatProject[] | null
  /** The chat in this pane, whose folder the editor shows. */
  shownId: string | null
  setWorkingDir: Store['setWorkingDir']
  moveToProject: Store['moveToProject']
  appendMessage: Store['appendMessage']
}

export function MoveChatHost(props: MoveChatHostProps) {
  const { confirm, dialog } = useConfirm()
  // Null once this pane is closed: what it knew of the chats is old then.
  const now = useRef<MoveChatHostProps | null>(props)
  now.current = props

  const move = (id: string) => {
    const { appendMessage, setWorkingDir, moveToProject } = props
    const tell = (text: string) =>
      appendMessage(id, makeSystemNotice(text, 'warn'))
    const chat = () => now.current?.chats.find((one) => one.id === id)
    void moveToWorktree(id, {
      chat,
      projects: () => now.current?.projects ?? null,
      isArchived: isChatArchived,
      ask: (question) =>
        confirm({
          title: `Move “${chat()?.title}” without the changes?`,
          description: question,
          confirmLabel: 'Move',
        }),
      apply: (made, from, project) => {
        // The new folder lies outside the project's.
        const joins = project !== null && !chat()?.projectId
        setWorkingDir(id, made.folder, { keep: true, remember: false })
        appendMessage(
          id,
          makeWorkingDirNotice({
            path: made.folder,
            previousPath: from,
            cause: 'selected',
          }),
        )
        if (made.note) appendMessage(id, makeSystemNotice(made.note))
        if (joins)
          moveToProject(id, project.id).catch((err) =>
            tell(
              `the chat could not be put into ${project.name}: ${errText(err)}`,
            ),
          )
        if (now.current?.shownId === id) void syncEditorWorkspace(made.folder)
        void setUpWorktree(id, { ...made, origin: { dir: from, project } })
      },
      tell,
    })
  }
  const latest = useRef(move)
  latest.current = move
  useEffect(() => {
    const off = onMoveChatRequest({
      shows: (id) => now.current?.shownId === id,
      move: (id) => latest.current(id),
    })
    return () => {
      off()
      now.current = null
    }
  }, [])
  return dialog
}
