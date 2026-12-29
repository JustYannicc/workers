/**
 * Outside requests to show one chat: a setup wizard example, a page that
 * started a turn, a `@session` pill. A chat pane on its narrow list page
 * follows them into its chat page; a change of the active chat alone (a
 * deletion moving on to the next chat) does not move it.
 */
type ChatShownListener = (conversationId: string) => void

const listeners = new Set<ChatShownListener>()

export function requestChatShown(conversationId: string): void {
  for (const listener of listeners) listener(conversationId)
}

export function onChatShownRequest(listener: ChatShownListener): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

/** A message of a chat, and what to look for in it. */
export interface ChatHit {
  entryId: string
  words: string
  /** One word of them, should they not stand together on the page. */
  word: string
}

type FindListener = () => void

const findListeners = new Set<FindListener>()
let pendingFind: (ChatHit & { conversationId: string; until: number }) | null =
  null
/** A chat that takes longer to show was left again. */
const FIND_WAITS_MS = 15_000

/**
 * Asks the chat to open its search at a message. The request waits for that
 * chat to be on screen; opening any chat without one (`null`) drops it.
 */
export function requestFindInChat(
  conversationId: string,
  hit: ChatHit | null,
): void {
  pendingFind = hit && {
    ...hit,
    conversationId,
    until: Date.now() + FIND_WAITS_MS,
  }
  if (hit) for (const listener of findListeners) listener()
}

export function hasFindRequest(conversationId: string): boolean {
  return (
    pendingFind?.conversationId === conversationId &&
    Date.now() < pendingFind.until
  )
}

/** The request for this chat, once. */
export function takeFindRequest(conversationId: string): ChatHit | null {
  if (!pendingFind || !hasFindRequest(conversationId)) return null
  const { entryId, words, word } = pendingFind
  pendingFind = null
  return { entryId, words, word }
}

export function onFindRequest(listener: FindListener): () => void {
  findListeners.add(listener)
  return () => {
    findListeners.delete(listener)
  }
}

/** The latest request waits for a pane when none is mounted yet, so what was
 *  asked for while the chat page is still opening is not lost. */
function heldRequests<T>() {
  const waiting = new Set<(request: T) => void>()
  let pending: { request: T } | null = null
  return {
    request: (request: T): void => {
      if (waiting.size === 0) {
        pending = { request }
        return
      }
      for (const listener of waiting) listener(request)
    },
    on: (listener: (request: T) => void): (() => void) => {
      waiting.add(listener)
      if (pending !== null) {
        const { request } = pending
        pending = null
        listener(request)
      }
      return () => {
        waiting.delete(listener)
      }
    },
  }
}

/**
 * Outside requests for a new chat, dispatched from the app shell: one that
 * asks for its project, one in the project of the chat that is open, or of the
 * one New chat was pressed in while its question was still up, and one without
 * a project.
 */
export type ChatDialog =
  | 'new-chat'
  | 'new-chat-here'
  | 'new-chat-where-asked'
  | 'new-chat-without-project'
  | 'add-project'

const dialogs = heldRequests<ChatDialog>()
export const requestChatDialog = dialogs.request
export const onChatDialogRequest = dialogs.on

/** A chat in a project's folder, once the project was added. */
export interface ProjectChatRequest {
  folder: string
  /** The unsent chat the project was picked for; without it, a new one. */
  chatId?: string
}

const projectChats = heldRequests<ProjectChatRequest>()
export const requestProjectChat = projectChats.request
export const onProjectChatRequest = projectChats.on

/** Another chat of the list: so many rows on, or the one at this place. */
export type ChatMove = { step: 1 | -1 } | { index: number }

type ChatMoveListener = (move: ChatMove) => void

const moveListeners = new Set<ChatMoveListener>()
let pendingMove: { move: ChatMove; until: number } | null = null
/** How long a key pressed before its pane is there still counts. */
const MOVE_WAITS_MS = 5_000

/** Asks the chat pane to open another chat of its list. It waits for a pane
 *  the way a dialog does. */
export function requestChatMove(move: ChatMove): void {
  if (moveListeners.size === 0) {
    pendingMove = { move, until: Date.now() + MOVE_WAITS_MS }
    return
  }
  for (const listener of moveListeners) listener(move)
}

export function onChatMoveRequest(listener: ChatMoveListener): () => void {
  moveListeners.add(listener)
  if (pendingMove !== null) {
    const { move, until } = pendingMove
    pendingMove = null
    if (Date.now() < until) listener(move)
  }
  return () => {
    moveListeners.delete(listener)
  }
}
