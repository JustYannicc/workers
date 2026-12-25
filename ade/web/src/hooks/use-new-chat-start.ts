/**
 * Seats an unsent chat nobody touched on the model new chats start on
 * (`harness::new-chat-model`: the project's own, else the global one, else the
 * fallback while that one is out of usage). The harness decides, so a chat
 * that a schedule starts gets the same one.
 */
import { useEffect } from 'react'
import { type NewChatStart, readNewChatStart } from '@/lib/new-chats'

export interface NewChatStartInput {
  /** The unsent chat; null when there is nothing to seat. */
  chat: {
    id: string
    projectId?: string
    root?: string
    /** Its id at the harness; absent before it has one. */
    sessionId?: string
  } | null
  /** Changes with every setting the answer depends on. */
  settings: string
  /** Null: nothing is set, the rules without a default stand. */
  seat: (id: string, start: NewChatStart | null) => void
}

/** The last answer by question: the next new chat starts on it at once. */
const answers = new Map<string, NewChatStart | null>()

export function useNewChatStart({ chat, settings, seat }: NewChatStartInput) {
  const id = chat?.id ?? null
  const projectId = chat?.projectId
  const root = chat?.root
  const sessionId = chat?.sessionId
  useEffect(() => {
    if (!id) return
    const key = JSON.stringify([projectId, root, settings])
    const known = answers.get(key)
    if (known !== undefined) seat(id, known)
    let open = true
    readNewChatStart({ projectId, root, sessionId }).then(
      (start) => {
        answers.set(key, start)
        if (open) seat(id, start)
      },
      () => {
        // It stays on what it has; a send without a model asks the harness too.
      },
    )
    return () => {
      open = false
    }
  }, [id, projectId, root, sessionId, settings, seat])
}

export function resetNewChatStartForTests(): void {
  answers.clear()
}
