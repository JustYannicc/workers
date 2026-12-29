interface Listener {
  /** Whether this pane has the chat open. */
  shows: (chatId: string) => boolean
  move: (chatId: string) => void
}

const hosts: Listener[] = []

/** Move a chat into a new worktree, as the person asked for it in its menu: in
    the pane that has it open, which stays as long as they look at it. */
export function requestMoveChat(chatId: string): void {
  const host = hosts.filter((one) => one.shows(chatId)).at(-1) ?? hosts.at(-1)
  host?.move(chatId)
}

export function onMoveChatRequest(listener: Listener): () => void {
  hosts.push(listener)
  return () => {
    const index = hosts.lastIndexOf(listener)
    if (index !== -1) hosts.splice(index, 1)
  }
}
