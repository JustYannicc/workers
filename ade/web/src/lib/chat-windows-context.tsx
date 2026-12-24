import {
  createContext,
  type ReactNode,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useSyncExternalStore,
} from 'react'
import type { DraftHandover } from '@/hooks/lib/draft-handover'
import { replaceHash } from '@/hooks/use-hash-route'
import { MOBILE_LAYOUT_QUERY, useMediaQuery } from '@/hooks/use-media-query'
import type { ChatPlace } from '@/lib/chat-places'
import { chatWindowSession } from '@/lib/chat-window-identity'
import {
  type ChatWindowTarget,
  keepTargetForReload,
  takeTargetAfterReload,
} from '@/lib/chat-window-target'
import { ChatWindows } from '@/lib/chat-windows'
import { bootEngineId } from '@/lib/engine-storage'
import { anyDirty } from '@/lib/workspace-guards'
import type { Conversation } from '@/types/chat'

/** A phone held sideways, or a small tablet: no windows to put beside each other. */
const TOUCH_NARROW_QUERY = '(hover: none) and (max-width: 1023px)'

const ChatWindowsContext = createContext<ChatWindows | null>(null)

/** This page's chat windows, talking to the others on the same engine. */
export function createChatWindows(): ChatWindows {
  return new ChatWindows({
    own: chatWindowSession(),
    window,
    openChannel: () =>
      typeof BroadcastChannel === 'undefined'
        ? null
        : new BroadcastChannel(`iii-chat-windows:${bootEngineId()}`),
    become: (hash, next) => {
      if (next) keepTargetForReload(next)
      replaceHash(hash)
      window.location.reload()
    },
  })
}

type ChatStore = DraftHandover & { openConversation: (id: string) => void }

/**
 * Joins the page to the other windows and hands them down, inside the
 * conversations provider, whose `store` holds the drafts and opens chats.
 * `onShow` places anything else another window sent here.
 */
export function ChatWindowsProvider({
  windows,
  store,
  onShow,
  children,
}: {
  windows: ChatWindows
  store: ChatStore
  onShow?: (target: Exclude<ChatWindowTarget, { kind: 'chat' }>) => void
  children: ReactNode
}) {
  const latest = useRef({ store, onShow })
  useEffect(() => {
    latest.current = { store, onShow }
  })
  useEffect(() => {
    const show = (target: ChatWindowTarget) =>
      target.kind === 'chat'
        ? latest.current.store.openConversation(target.id)
        : latest.current.onShow?.(target)
    const stop = windows.start({
      show,
      settleDraft: (id) => latest.current.store.settleDraft(id),
      handOverDraft: (id) => latest.current.store.handOverDraft(id),
      passOnDraft: (id) => latest.current.store.passOnDraft(id),
      takeBackDraft: (id, unsaved) =>
        latest.current.store.takeBackDraft(id, unsaved),
      unsavedDraft: (id) => latest.current.store.unsavedDraft(id),
      hasUnsavedWork: anyDirty,
    })
    // This page was a chat's window a moment ago and went on as the main one.
    if (windows.own === null) {
      const next = takeTargetAfterReload()
      if (next) show(next)
    }
    return stop
  }, [windows])
  return (
    <ChatWindowsContext.Provider value={windows}>
      {children}
    </ChatWindowsContext.Provider>
  )
}

/** `null` outside the workspace (a worker page alone, a story). */
export function useChatWindows(): ChatWindows | null {
  return useContext(ChatWindowsContext)
}

const nothing = () => () => {}

/** Where the chat is, seen from this window. */
export function useChatPlace(id: string | undefined): ChatPlace {
  const windows = useChatWindows()
  return useSyncExternalStore(
    windows?.subscribe ?? nothing,
    () => (windows && id ? windows.place(id) : 'here'),
    () => 'here',
  )
}

export function useChatWindowNotice(windows: ChatWindows): string | null {
  return useSyncExternalStore(windows.subscribe, () => windows.notice)
}

export function useChatWindowLeft(windows: ChatWindows): boolean {
  return useSyncExternalStore(windows.subscribe, () => windows.left)
}

export interface ChatWindowEntry {
  label: string
  disabled?: boolean
  /** Why it is greyed out. */
  hint?: string
  run: () => void
}

/**
 * The menu entry that moves a chat between windows, or `null` where there is
 * none: on a phone, and in a browser whose windows can't talk to each other.
 */
export function useChatWindowEntry(
  conversation: Pick<Conversation, 'id' | 'draft'> | null,
): ChatWindowEntry | null {
  const windows = useChatWindows()
  const phone = useMediaQuery(MOBILE_LAYOUT_QUERY)
  const touchNarrow = useMediaQuery(TOUCH_NARROW_QUERY)
  const small = phone || touchNarrow
  const id = conversation?.id
  const unsent = conversation?.draft === true
  // The same entry until something about it changes: menus and the palette
  // build their rows from it.
  return useMemo(() => {
    if (!windows || id === undefined) return null
    // Also on a phone: it is the way out of an address opened there.
    if (id === windows.own)
      return {
        label: 'Return to main window',
        run: () => void windows.returnToMain(),
      }
    if (small || typeof BroadcastChannel === 'undefined') return null
    return {
      label: 'Open in its own window',
      ...(unsent ? { disabled: true, hint: 'Send a message first' } : {}),
      run: () => windows.open(id),
    }
  }, [windows, id, unsent, small])
}
