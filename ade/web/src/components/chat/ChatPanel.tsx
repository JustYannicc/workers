import { PanelLeft, PanelRight, SquarePen } from '@iii-workers/icons'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  NewChatDialog,
  type NewChatDraft,
} from '@/components/chat/NewChatDialog'
import {
  AskProject,
  type AskProjectHandle,
  type NewChatStart,
} from '@/components/projects/AskProject'
import { ProjectDialogHost } from '@/components/projects/ProjectDialogHost'
import { requestProjectDialog } from '@/components/projects/project-dialog-request'
import { useTurnIntoProject } from '@/components/projects/useTurnIntoProject'
import { ArchiveQuestion } from '@/components/sidebar/ArchiveQuestion'
import { ConversationSidebar } from '@/components/sidebar/ConversationSidebar'
import { conversationBadges } from '@/components/sidebar/conversation-badges'
import { SettledLine } from '@/components/sidebar/RowSettle'
import { UndoNoticeAway } from '@/components/sidebar/UndoNotice'
import { useUndoableList } from '@/components/sidebar/use-undoable-list'
import { Button } from '@/components/ui/Button'
import { ConfirmDialog } from '@/components/ui/ConfirmDialog'
import { IconButton } from '@/components/ui/IconButton'
import { PageHeader, PageSidebar } from '@/components/ui/PageChrome'
import { StatusPanel } from '@/components/ui/StatusPanel'
import { UNMOUNT_WHEN_LEFT } from '@/components/workspace/kept-workspaces'
import { NO_GROUPING } from '@/hooks/use-chat-grouping'
import { NO_SETTLING, NO_SNOOZING } from '@/hooks/use-chat-placement'
import { useChatProjects } from '@/hooks/use-chat-projects'
import { NO_READING } from '@/hooks/use-chat-reading'
import { useChatSettings } from '@/hooks/use-chat-settings'
import { useContainerNarrow } from '@/hooks/use-container-narrow'
import { blankDraft } from '@/hooks/use-conversations'
import { useConversationsWithLimitWaits } from '@/hooks/use-conversations-with-limit-waits'
import { useDefaultWorkingDir } from '@/hooks/use-default-working-dir'
import { NO_DRAFT_GROUPS } from '@/hooks/use-draft-groups'
import { useLimitWaits } from '@/hooks/use-limit-waits'
import { useConversationsWithLinkReadings } from '@/hooks/use-link-readings'
import { hasDesktopPointer, useMediaQuery } from '@/hooks/use-media-query'
import {
  needsAreKnown,
  useConversationsWithNeeds,
  useNeedsYou,
} from '@/hooks/use-needs-you'
import {
  useConversationsWithWaiting,
  useObserverWaiting,
} from '@/hooks/use-observer-waiting'
import { useSharedFolders } from '@/hooks/use-shared-folders'
import { useStableCallback } from '@/hooks/use-stable-callback'
import { useWakeTime } from '@/hooks/use-wake-time'
import { isChildSession } from '@/lib/archive-calls'
import { useRecentFolderPaths } from '@/lib/backend/folders'
import { NO_PROJECT } from '@/lib/backend/projects'
import { closeSideChat } from '@/lib/backend/side-chats'
import {
  endSideChat,
  isSideChat,
  markDisplayed,
  SIDE_CHAT_QUESTION_KEY,
  shownInAnyTab,
  sideChatOf,
  sideChatsLeftByClosedTabs,
  sideChatsMadeHere,
} from '@/lib/chat-aside'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import { useChatDraftSeed } from '@/lib/chat-draft-seeds'
import { type ChatGroup, chatGroupsOf } from '@/lib/chat-groups'
import { useChatListArrangement } from '@/lib/chat-list-arrangement'
import { chatForMove, orderWithoutList } from '@/lib/chat-move'
import { chatOrder } from '@/lib/chat-order'
import {
  claimChatPaneLead,
  hasChatPane,
  isChatPaneLead,
  loadPaneChat,
  mountChatPane,
  pendingShownChat,
  savePaneChat,
  useIsChatPaneLead,
} from '@/lib/chat-pane-selection'
import {
  type ChatDialog,
  onChatDialogRequest,
  onChatMoveRequest,
  onChatShownRequest,
  onProjectChatRequest,
  type ProjectChatRequest,
} from '@/lib/chat-requests'
import { type SettleView, settleViews } from '@/lib/chat-settled'
import { asleepChats } from '@/lib/chat-snooze'
import { chatWindowSession } from '@/lib/chat-window-identity'
import { useReportPaneChat } from '@/lib/chats-on-screen'
import {
  attachToChat,
  claimDraftSend,
  composerForSession,
  requestComposerFocus,
  sendDraftWhenReady,
} from '@/lib/composer-insert'
import { useConversationsCtx } from '@/lib/conversations-context'
import { errText } from '@/lib/errors'
import { useFinishedUnseen } from '@/lib/finished-unseen'
import { NEUTRAL_SURFACE } from '@/lib/neutral-surface'
import {
  chatInFolderOf,
  draftFromStart,
  NOTHING_PASTED,
  unsentChat,
} from '@/lib/new-chat-draft'
import { useNewChatMode } from '@/lib/new-chat-mode'
import { placeBeside } from '@/lib/new-chat-places'
import { hasUsedChats } from '@/lib/new-chat-rows'
import { isAskingForProject } from '@/lib/palette/new-chat-page'
import { requestPaletteOpen } from '@/lib/palette/open-request'
import { usePinnedConversations } from '@/lib/pinned-conversations'
import { useSeenFailures } from '@/lib/seen-failures'
import { useWokenChats } from '@/lib/seen-wakes'
import {
  getRemovalPreview,
  type RemovalPreview,
} from '@/lib/sessions/removal-preview'
import { useChatsOnScreen } from '@/lib/shown-chats'
import { draftLike, noticeInterruptedSends } from '@/lib/start-in-background'
import { saveNewChatNoProject } from '@/lib/storage'
import { offerUndo } from '@/lib/undo-offers'
import { cn } from '@/lib/utils'
import type { Conversation } from '@/types/chat'
import type { PageCommandsApi, PanelSide } from '@/types/injectable-ui'
import { BackgroundNotices } from './BackgroundNotices'
import { ChatUnlessInItsWindow } from './ChatInItsWindow'
import { ChatView } from './ChatView'
import { ClaudeAccountsDialogHost } from './ClaudeAccountsDialog'
import { ConversationLoadNotice } from './ConversationLoadNotice'
import { CustomSnoozeDialogHost } from './CustomSnoozeDialog'
import { ImportConversationsDialog } from './ImportConversationsDialog'
import { useLeftServers } from './LeftServers'
import { SavedChat, SavedChatPane, useSavedEnd } from './SavedChat'
import { SnoozedLine } from './SnoozeMenu'
import { useGroupActions } from './use-group-actions'
import { useLeaveArchived } from './use-leave-archived'
import { useMarkUnread } from './use-mark-unread'
import { useSettleActions } from './use-settle-actions'
import { useSettleCommands } from './use-settle-commands'
import { useSnoozeActions } from './use-snooze-actions'
import { useSnoozeCommands } from './use-snooze-commands'

// viewport: phone chrome — the sm and md utilities here are the console's
// phone-vs-desktop presentation (touch sizes, 16px text, sheet vs popover),
// not pane layout; see viewport-breakpoint-conformance.test.ts.

export type ChatPanelDensity = 'route' | 'dock'

interface ChatPanelProps {
  density?: ChatPanelDensity
  /** Session pinned to this workspace pane; leaves the global chat untouched. */
  conversationId?: string
  /**
   * The hosting workspace pane (`chatPaneKey(tab, pane)`): an unpinned pane
   * keeps its own chat under it instead of mirroring the one picked last
   * anywhere (`lib/chat-pane-selection`). Absent, the panel shows the
   * active chat.
   */
  paneKey?: string
  /** Outer edge occupied by this pane in a split workspace. */
  panelSide?: PanelSide
  /** Close the hosting pane — the header's standard ✕ when present. */
  onRequestClose?: () => void
  /** The pane can be seen: not behind another tab. */
  visible?: boolean
  /** The pane's command registrar; chat's keys and palette rows go through it. */
  commands?: PageCommandsApi
}

/**
 * Container width (px) below which the panel collapses to the drill-in
 * session-list ⇄ chat flow (same pattern as the directory worker's page).
 * Keeps split workspace columns useful while still collapsing genuinely
 * narrow containers. Phone viewports are handled separately so this logic
 * stays aligned with Tailwind's `sm` breakpoint.
 */
const NARROW_BELOW = 560
/**
 * A side chat untouched this long ends (see the effect below)… On an engine
 * with side chats that only ever ends an empty one: `close` keeps a side
 * chat with messages (chat-projects §2.4).
 */
const SIDE_CHAT_IDLE_MS = 2 * 60 * 60 * 1000
/** …checked this often while the ADE stays open. */
const SIDE_CHAT_SWEEP_MS = 5 * 60 * 1000
const MOBILE_VIEWPORT_QUERY = '(max-width: 639px)'

const FIELDS =
  'input, textarea, select, iframe, [contenteditable="true"], [role="textbox"]'

/** Whether somebody writes somewhere on the page, but not in this pane. */
function writesOutside(pane: HTMLElement | null): boolean {
  const at = document.activeElement
  return at?.matches(FIELDS) === true && !pane?.contains(at)
}

/**
 * The chat surface: conversation sidebar + active chat.
 *
 * Layout adapts both to the panel width (the console can host it in panes)
 * and to the phone breakpoint used by the surrounding UI. In narrow mode,
 * the session list is its own full-width page; opening a conversation swaps
 * it for the chat with a ← back button. The view defaults to the chat so
 * squeezing a pane mid-conversation never yanks the operator to the list.
 */
export function ChatPanel({
  density = 'route',
  conversationId,
  paneKey,
  panelSide = 'left',
  onRequestClose,
  visible = true,
  commands,
}: ChatPanelProps) {
  const {
    conversations,
    conversationRecords,
    activeId,
    active,
    watchConversation,
    createNew,
    discardDraft,
    select,
    rename,
    saveDetails,
    moveToProject,
    moveChatsToProject,
    remove,
    setModel,
    seatNewChat,
    setThinkingLevel,
    setSpeed,
    setWorkingDir,
    chooseNoProject,
    setSystemPrompt,
    setAgentProfile,
    getDraftText,
    setDraftText,
    getDraftAttachments,
    setDraftAttachments,
    appendMessage,
    updateMessage,
    compactConversation,
    backend,
    modelOptions,
    catalogLoading,
    connectionState,
    conversationsLoading,
    conversationsError,
    savedChatList: savedList,
    savedChats,
    conversationLoadErrors,
    retryConversations,
    olderConversations,
    archivedConversations,
    settling = NO_SETTLING,
    snoozing = NO_SNOOZING,
    grouping = NO_GROUPING,
    pinning,
    reading = NO_READING,
    draftGroups = NO_DRAFT_GROUPS,
    missingConversationIds,
    restoreDraft,
    addDraft,
    shellAvailable,
    shellLoading,
    openConversationInPanel,
    openConversation,
  } = useConversationsCtx()
  const drafts = {
    getDraftText,
    setDraftText,
    getDraftAttachments,
    setDraftAttachments,
  }
  const [importOpen, setImportOpen] = useState(false)
  const pinned = conversationId !== undefined
  // Chat projects (chat-projects §1.3): only on an engine that has them.
  const realBackend = backend.id === 'real'
  const chatProjects = useChatProjects(realBackend)
  // The launch folder: under No project, a chat there shows no folder line.
  const defaultFolder = useDefaultWorkingDir(
    chatProjects.available && chatProjects.loaded,
  )
  const sharedFolders = useSharedFolders(
    chatProjects.available && chatProjects.loaded,
  )
  const chatCaps = useChatCapabilities(realBackend)
  const chatSettings = useChatSettings(realBackend)
  // An unpinned workspace pane keeps its own chat: picking another chat in
  // another tab or pane leaves this one where it was. Its first chat is one
  // an outside request opened it for, else the one it showed last, else the
  // active chat.
  const ownKey = pinned ? undefined : paneKey
  const [ownId, setOwnId] = useState<string | null>(() =>
    ownKey === undefined
      ? null
      : (pendingShownChat() ?? loadPaneChat(ownKey) ?? activeId),
  )
  /* A pane's chat stays in it when it is archived elsewhere, and until the
     pane goes on from one archived here. */
  const openable = useMemo(
    () => [
      ...conversations,
      ...archivedConversations.chats,
      ...archivedConversations.below,
    ],
    [conversations, archivedConversations],
  )
  const ownConversation =
    ownKey !== undefined && ownId
      ? openable.find((conversation) => conversation.id === ownId)
      : undefined
  // A pane that opens before its chat is listed waits for it and shows the
  // active one meanwhile. After a reload that is an empty draft, all the list
  // holds until the engine answers. It keeps showing that one until the effect
  // below has decided: for one render the other chat would take the caret from
  // somebody who has begun to write.
  const [waiting, setWaiting] = useState(
    () => ownKey !== undefined && ownId !== null && !ownConversation,
  )
  // A pinned column keeps showing its chat when another client archives it:
  // the sidebar drops the conversation, the record stays (chat-archive §7).
  const displayedConversation = pinned
    ? ((conversationRecords ?? conversations).find(
        (conversation) => conversation.id === conversationId,
      ) ?? null)
    : waiting
      ? active
      : (ownConversation ?? active)
  const displayedId = pinned
    ? conversationId
    : (displayedConversation?.id ?? activeId)
  // A chat that opens takes the caret in the pane the person is in, unless it
  // comes back by itself while they write elsewhere. Decided once per chat: a
  // press on the pane later must not pull the caret into the composer.
  const leadsNow = useIsChatPaneLead(ownKey)
  const [quietId, setQuietId] = useState<string | null>(null)
  const [opened, setOpened] = useState({ id: displayedId, caret: true })
  if (opened.id !== displayedId) {
    setOpened({ id: displayedId, caret: leadsNow && displayedId !== quietId })
    setQuietId(null)
  }

  useReportPaneChat(paneKey, displayedId)
  // The chat this pane waits for, from the last visit, unless somebody has
  // begun to write in the one that stands in for it.
  const savedEnd = useSavedEnd(savedChats, waiting ? ownId : displayedId)
  useEffect(() => {
    if (!displayedId) return
    return watchConversation(displayedId)
  }, [displayedId, watchConversation])
  // A pinned column showing an unsent draft (a worker page's side chat) that this browser doesn't have — it was
  // opened in another browser, or before a reload — is brought back from the seed the layout keeps for it.
  const pinnedMissing =
    pinned &&
    conversationId !== undefined &&
    !displayedConversation &&
    missingConversationIds.has(conversationId)
  const draftSeed = useChatDraftSeed(pinnedMissing ? conversationId : undefined)
  useEffect(() => {
    if (pinnedMissing && conversationId !== undefined && draftSeed)
      restoreDraft(conversationId, draftSeed)
  }, [pinnedMissing, conversationId, draftSeed, restoreDraft])
  // A remembered chat outside the loaded list resolves through a watch, the
  // way a pinned pane's does.
  const unresolvedOwnId =
    ownKey !== undefined && !ownConversation ? ownId : null
  useEffect(() => {
    if (!unresolvedOwnId) return
    return watchConversation(unresolvedOwnId)
  }, [unresolvedOwnId, watchConversation])

  // A remembered chat that no longer exists (an unsent draft from before a
  // reload, a deleted chat, another stack's chat) is let go: the pane falls
  // back to the active chat instead of holding an id nothing will show.
  const ownGone =
    ownKey !== undefined &&
    ownId !== null &&
    !ownConversation &&
    missingConversationIds.has(ownId)
  useEffect(() => {
    if (ownGone) setOwnId(null)
  }, [ownGone])

  useEffect(() => {
    if (ownKey !== undefined && ownId) savePaneChat(ownKey, ownId)
  }, [ownKey, ownId])
  // The lead pane (the one used last) follows the active chat; on mount, a
  // pane that takes the lead (a workspace tab switched to) hands its own
  // chat back to the store instead, so the active chat is the one in front
  // of the person.
  const conversationsRef = useRef(conversations)
  conversationsRef.current = conversations
  const openableRef = useRef(openable)
  openableRef.current = openable
  const ownIdRef = useRef(ownId)
  ownIdRef.current = ownId
  const handedBackRef = useRef(false)
  /** The chat that just came back by itself: nobody asked to see it. */
  const broughtBackRef = useRef<string | null>(null)
  /** The active chat a waiting pane last had no part in. */
  const givenIdRef = useRef<string | null>(null)
  const surfaceRef = useRef<HTMLDivElement | null>(null)
  // Also when a workspace kept behind another comes back to the screen.
  useEffect(() => {
    if (!ownKey) return
    const asked = pendingShownChat()
    if (asked) {
      ownIdRef.current = asked
      setOwnId(asked)
    }
    handedBackRef.current = false
    return mountChatPane(ownKey)
  }, [ownKey])
  useEffect(() => {
    if (ownKey === undefined) return
    const leads = isChatPaneLead(ownKey)
    const own = ownIdRef.current
    const known = openable.some((c) => c.id === own)
    if (waiting) {
      // The first chat the store settles on is nobody's choice, and what
      // becomes active while another pane leads is that pane's doing.
      const settled = openable.some((c) => c.id === activeId)
      if (givenIdRef.current === null ? settled : !leads)
        givenIdRef.current = activeId
      const picked =
        givenIdRef.current !== null &&
        activeId !== own &&
        activeId !== givenIdRef.current
      if (own && !picked && !known && !missingConversationIds.has(own)) return
      if (picked) handedBackRef.current = true
      else if (known && own !== activeId && writesOutside(surfaceRef.current))
        setQuietId(own)
      setWaiting(false)
    }
    if (!leads) return
    if (!handedBackRef.current) {
      handedBackRef.current = true
      // Only a chat the store knows is handed back: `select` holds an
      // unknown id until it loads, and one that never will (gone since)
      // would leave the pane on "No chat selected".
      if (own && own !== activeId && known) {
        broughtBackRef.current = own
        select(own)
        return
      }
    }
    if (activeId && activeId !== own) setOwnId(activeId)
  }, [ownKey, activeId, select, openable, missingConversationIds, waiting])
  // Pressing or focusing the pane makes it the lead and its chat active.
  const claimLead = useCallback(() => {
    if (ownKey === undefined || isChatPaneLead(ownKey)) return
    claimChatPaneLead(ownKey)
    // A press alone is no choice: a pane that waits goes on waiting.
    if (waiting) return
    handedBackRef.current = true
    const own = ownIdRef.current
    if (own && openableRef.current.some((c) => c.id === own)) select(own)
  }, [ownKey, select, waiting])
  /** Show `id` in this pane (and make it the active chat). */
  const showInPane = useCallback(
    (id: string) => {
      if (ownKey !== undefined) {
        claimChatPaneLead(ownKey)
        handedBackRef.current = true
        setWaiting(false)
        setOwnId(id)
        setOpened({ id, caret: true })
      }
    },
    [ownKey],
  )
  // Somebody uses the chat a waiting pane shows meanwhile: they stay in it.
  const keepStandIn = useCallback(() => {
    if (displayedId) showInPane(displayedId)
  }, [displayedId, showInPane])

  // With the engine's side chats, every ending below goes through
  // `harness::side-chat::close`, which deletes a side chat only when nothing
  // was sent in it; one with messages stays until it is deleted or kept.
  const engineSideChats = chatCaps.sideChats
  const endWith = useCallback(
    (id: string): Promise<void> =>
      engineSideChats ? closeSideChat(id).then(() => undefined) : remove(id),
    [engineSideChats, remove],
  )
  // Side chats end, besides Discard: two hours untouched, with their main
  // chat (deleted here, in another tab or elsewhere: the list marks it
  // missing), and when every ADE tab of this browser is closed. Leaving a
  // conversation keeps them. One whose conversation a panel of this tab
  // shows is never idle.
  useEffect(
    () => (displayedId ? markDisplayed(displayedId) : undefined),
    [displayedId],
  )
  // The server's list, not the local draft the list boots with — and, on a
  // real engine, its catalogue: whether an ending deletes or asks `close`.
  const listed =
    !conversationsLoading &&
    !conversationsError &&
    (!realBackend || chatCaps.loaded)
  useEffect(() => {
    if (!listed) return
    // Never one still working, nor one any tab of the browser shows.
    const sweep = async () => {
      const cutoff = Date.now() - SIDE_CHAT_IDLE_MS
      const idle = conversationsRef.current.filter(
        (conversation) =>
          sideChatOf(conversation) !== null &&
          !(SIDE_CHAT_QUESTION_KEY in (conversation.sessionMetadata ?? {})) &&
          conversation.updatedAt < cutoff &&
          conversation.status !== 'working',
      )
      if (idle.length === 0) return
      const shown = await shownInAnyTab()
      for (const conversation of idle) {
        const main = sideChatOf(conversation)
        if (main !== null && !shown.has(main) && !shown.has(conversation.id)) {
          endSideChat(conversation.id, endWith)
        }
      }
    }
    // A microtask: a pane mounted in the same commit has marked what it
    // shows by then.
    queueMicrotask(() => void sweep())
    const timer = window.setInterval(() => void sweep(), SIDE_CHAT_SWEEP_MS)
    return () => window.clearInterval(timer)
  }, [listed, endWith])
  const [leftByClosedTabs, setLeftByClosedTabs] = useState<readonly string[]>(
    [],
  )
  useEffect(() => {
    void sideChatsLeftByClosedTabs().then(setLeftByClosedTabs)
  }, [])
  useEffect(() => {
    if (!listed) return
    for (const id of leftByClosedTabs) {
      const conversation = conversations.find((c) => c.id === id)
      if (!conversation) continue
      if (
        isSideChat(conversation) &&
        !(SIDE_CHAT_QUESTION_KEY in (conversation.sessionMetadata ?? {}))
      )
        endSideChat(id, endWith)
      // Kept in another browser: not a side chat any more.
      else sideChatsMadeHere.delete(id)
    }
  }, [listed, leftByClosedTabs, conversations, endWith])
  useEffect(() => {
    // The engine deletes a conversation's side chats with its tree.
    if (!listed || engineSideChats || !missingConversationIds?.size) return
    for (const conversation of conversations) {
      const main = sideChatOf(conversation)
      if (
        main !== null &&
        missingConversationIds.has(main) &&
        !(SIDE_CHAT_QUESTION_KEY in (conversation.sessionMetadata ?? {}))
      ) {
        endSideChat(conversation.id, remove)
      }
    }
  }, [listed, conversations, missingConversationIds, remove, engineSideChats])

  const [rootRef, containerNarrow] = useContainerNarrow(NARROW_BELOW)
  const mobileViewport = useMediaQuery(MOBILE_VIEWPORT_QUERY)
  const narrow = containerNarrow || mobileViewport
  // Which page the narrow flow shows. Only consulted while narrow; kept
  // across resizes so widening and re-squeezing lands where you left off.
  const [narrowView, setNarrowView] = useState<'list' | 'chat'>('chat')
  // Snapshot the identity: server deletion events can remove the sidebar row
  // before the tree operation is terminal, without dismissing this dialog.
  const [pendingRemoval, setPendingRemoval] = useState<RemovalPreview | null>(
    null,
  )
  const [checkingRemoval, setCheckingRemoval] = useState(false)
  const [previewError, setPreviewError] = useState<{
    id: string
    message: string
  } | null>(null)
  const previewWaitRef = useRef<symbol | null>(null)
  const [removalPending, setRemovalPending] = useState(false)
  const [removalError, setRemovalError] = useState<string | null>(null)
  const removalWaitRef = useRef<AbortController | null>(null)

  useEffect(
    () => () => {
      // Unmount only ends the browser subscription; it never stops a backend turn.
      previewWaitRef.current = null
      removalWaitRef.current?.abort()
      removalWaitRef.current = null
    },
    [],
  )

  // Header-level actions can create/select a conversation outside this
  // component. On phones, follow that new active id into the chat page.
  const stayOnListRef = useRef(false)
  const displayedIdRef = useRef(displayedId)
  displayedIdRef.current = displayedId
  const followed = useRef<string | null>(null)
  useEffect(() => {
    const byItself = broughtBackRef.current === displayedId
    broughtBackRef.current = null
    const stay = stayOnListRef.current
    stayOnListRef.current = false
    // Not when the pane only comes back to the screen: it may show the list.
    const shown = mobileViewport ? displayedId : null
    if (shown && !byItself && !stay && shown !== followed.current)
      setNarrowView('chat')
    followed.current = shown
  }, [displayedId, mobileViewport])

  const handleDiscardDraft = useCallback(
    (id: string, keyboard: boolean) => {
      const discarded = discardDraft(id)
      if (!discarded) return
      const { replacement } = discarded
      // A blank chat takes the open one's place, and gives it back on undo: a
      // phone stays on the list through both.
      stayOnListRef.current = replacement !== null
      offerUndo({
        kind: 'discard-draft',
        summary: (count) =>
          count === 1 ? 'Draft discarded' : `${count} drafts discarded`,
        undo: () => {
          stayOnListRef.current =
            replacement !== null && displayedIdRef.current === replacement
          discarded.undo()
        },
        commit: discarded.commit,
        focus: keyboard,
      })
    },
    [discardDraft],
  )

  // An outside request to show a chat (a setup wizard example, a page that
  // started a turn, a @session pill) also moves a narrow desktop pane off its
  // list. A new active id alone does not: deleting the open chat from the list
  // keeps the list, and so does a resize.
  useEffect(
    () =>
      pinned
        ? undefined
        : onChatShownRequest((id) => {
            setNarrowView('chat')
            // Asked for the chat that stands in: that is a choice too.
            if (waiting && leadsNow && id === displayedId) keepStandIn()
          }),
    [pinned, waiting, leadsNow, displayedId, keepStandIn],
  )

  /** The list as it was when a narrow pane left it for the chat. */
  const orderSeen = useRef<readonly string[] | null>(null)
  const handleSelect = useCallback(
    (id: string) => {
      // The list calls it a draft, so opening it must not send it.
      if (id !== displayedId) claimDraftSend(id)
      orderSeen.current = chatOrder(id) ?? orderSeen.current
      showInPane(id)
      select(id)
      setNarrowView('chat')
    },
    [select, showInPane, displayedId],
  )

  // New chat opens what the person chose in Settings: a blank chat (the
  // welcome screen and its composer) or the quick dialog (project, first
  // message, model), where the chat is born with its first message on the
  // way rather than as an empty draft.
  const newChatMode = useNewChatMode()
  const [newChatOpen, setNewChatOpen] = useState(false)
  const [newChatStart, setNewChatStart] = useState<NewChatStart | null>(null)
  const askProjectRef = useRef<AskProjectHandle>(null)
  const openNewChatDialog = useCallback((start: NewChatStart | null) => {
    setNewChatStart(start)
    setNewChatOpen(true)
  }, [])
  // The chat New chat was pressed in, for as long as its question is up.
  const askedFrom = useRef<Conversation | null>(null)
  const openNewChat = useCallback(() => {
    if (!isAskingForProject()) askedFrom.current = displayedConversation
    if (newChatMode === 'dialog') {
      // Already open: somebody may be writing in it.
      if (newChatOpen) return
      if (!askProjectRef.current?.askForDialog()) openNewChatDialog(null)
      return
    }
    const id = createNew()
    showInPane(id)
    setNarrowView('chat')
    askProjectRef.current?.ask(id)
  }, [
    newChatMode,
    newChatOpen,
    createNew,
    showInPane,
    openNewChatDialog,
    displayedConversation,
  ])
  // Start in background: the same choices in an empty chat, ready to write in.
  // Send and go on: the next chat of the list.
  const openNextChat = useCallback(
    (from: Conversation, nextId?: string | null) => {
      if (nextId && conversations.some(({ id }) => id === nextId)) {
        handleSelect(nextId)
        if (hasDesktopPointer()) requestComposerFocus()
        return
      }
      const next = draftLike(from)
      addDraft(next)
      handleSelect(next.id)
      // Not on a phone: its keyboard would come up over the notice.
      if (hasDesktopPointer()) requestComposerFocus()
    },
    [addDraft, handleSelect, conversations],
  )
  // biome-ignore lint/correctness/useExhaustiveDependencies: once, on boot.
  useEffect(() => {
    if (!pinned) void noticeInterruptedSends(backend.hasMessage)
  }, [])

  // In the project of the chat this pane shows; without one, New chat asks.
  const recentFolders = useRecentFolderPaths()
  const placeOf = (chat: Conversation | null) =>
    placeBeside(
      chat,
      chatProjects.projects,
      recentFolders,
      chatProjects.available,
    )
  const beside = placeOf(displayedConversation)
  const openNewChatBeside = (at = beside) => {
    if (!at) openNewChat()
    else if (newChatMode === 'page') handleProjectAdded(at.folder, true)
    else if (!newChatOpen)
      openNewChatDialog({
        ...NOTHING_PASTED,
        workingDir: at.folder,
        noProject: false,
      })
  }
  const openNewChatWithoutProject = () => {
    if (newChatMode === 'dialog') {
      if (!newChatOpen)
        openNewChatDialog({
          ...NOTHING_PASTED,
          workingDir: null,
          noProject: true,
        })
      return
    }
    // The unsent chat there is keeps what is written in it, as with New chat.
    const unsent = blankDraft(conversations, activeId, (chat) =>
      Boolean(
        (getDraftText?.(chat.id) ?? chat.draftText)?.trim() ||
          chat.draftAttachments?.length,
      ),
    )
    const id = createNew(unsent ? undefined : { text: '', noProject: true })
    showInPane(id)
    if (unsent) {
      if (unsent.projectId !== undefined && unsent.projectId !== NO_PROJECT)
        void moveToProject(id, NO_PROJECT).catch(() => undefined)
      chooseNoProject(id)
    }
    saveNewChatNoProject(true)
    setNarrowView('chat')
  }
  const startNewChat: Record<ChatDialog, () => void> = {
    'new-chat': openNewChat,
    'add-project': () => requestPaletteOpen({ page: 'add-project' }),
    'new-chat-here': () => openNewChatBeside(),
    'new-chat-where-asked': () => openNewChatBeside(placeOf(askedFrom.current)),
    'new-chat-without-project': openNewChatWithoutProject,
  }
  const startNewChatRef = useRef(startNewChat)
  startNewChatRef.current = startNewChat

  // The sidebar's verbs, beside the chat's own: both live in the same pane.
  useEffect(() => {
    if (pinned) return
    return commands?.register([
      {
        id: 'new-chat',
        title: 'New chat',
        detail: 'Start a chat',
        keywords: ['conversation', 'session', 'create'],
        run: () => startNewChatRef.current['new-chat'](),
      },
    ])
  }, [commands, pinned])

  // `send: false` is the dialog's "open as a full chat": the same choices,
  // left in a blank chat's composer for the person to finish.
  const handleNewChat = useCallback(
    (draft: NewChatDraft, { send = true }: { send?: boolean } = {}) => {
      const noProject = !draft.workingDir && draft.noProject === true
      // It carries on a chat without a project: in its folder, in none.
      const outside = draft.noProject ? draft.workingDir : null
      const id = createNew({
        text: draft.text,
        noProject,
        title: draft.title,
        ...(outside ? { outsideProjectsIn: outside } : {}),
      })
      showInPane(id)
      // A chat's own window has no other pane for it than one beside.
      if (chatWindowSession() !== null) openConversationInPanel(id)
      setSystemPrompt(id, draft.systemPrompt)
      // The profile first: it sets its own model and effort, and the
      // dialog's pickers (which may have overridden them) apply after.
      if (draft.agentProfile) setAgentProfile(id, draft.agentProfile)
      if (draft.start) {
        seatNewChat(id, draft.start.from, draft.start.picked)
      } else {
        if (draft.model) setModel(id, draft.model)
        setThinkingLevel(id, draft.thinkingLevel)
      }
      // The dialog's folder choice is the default for the next new chat.
      if (!outside && draft.workingDir) {
        // A folder it only goes on in, or only starts from for one task, is
        // not the next new chat's default.
        const { keepFolder: keep = false, ownWorktree = false } = draft
        setWorkingDir(id, draft.workingDir, {
          keep,
          remember: !keep && !ownWorktree,
          ...(ownWorktree ? { ownWorktree } : {}),
        })
        if (draft.projectId) void moveToProject(id, draft.projectId)
        if (!ownWorktree) saveNewChatNoProject(false)
      } else if (noProject) {
        saveNewChatNoProject(true)
      }
      // The chips ride in the chat's draft, so the composer opens holding
      // them and a decided send carries them with the text.
      if (draft.attachments.length > 0) {
        setDraftAttachments(id, draft.attachments)
      }
      if (send && (draft.text || draft.attachments.length > 0)) {
        sendDraftWhenReady(id, draft.text)
      }
      setNarrowView('chat')
    },
    [
      createNew,
      showInPane,
      setSystemPrompt,
      setAgentProfile,
      setModel,
      seatNewChat,
      setThinkingLevel,
      setWorkingDir,
      moveToProject,
      setDraftAttachments,
      openConversationInPanel,
    ],
  )

  const openChatUnsent = useCallback(
    (draft: NewChatDraft) => handleNewChat(draft, { send: false }),
    [handleNewChat],
  )
  const startAnotherChat = useCallback(
    async (start: NewChatStart) =>
      handleNewChat(await draftFromStart(start), { send: false }),
    [handleNewChat],
  )

  // A new chat scoped to a project's folder, so the first message lands
  // where the user pointed.
  const handleProjectAdded = useCallback(
    (path: string, orNext?: boolean) => {
      const id = createNew()
      showInPane(id)
      setWorkingDir(id, path)
      askProjectRef.current?.check(id, path, orNext)
      saveNewChatNoProject(false)
      setNarrowView('chat')
    },
    [createNew, setWorkingDir, showInPane],
  )

  // From the header's breadcrumb. A pinned pane keeps its chat, so there the
  // new one opens where chats do.
  const handleCreateInProject = useCallback(
    (folder: string) => {
      if (!pinned) return handleProjectAdded(folder)
      const id = createNew()
      setWorkingDir(id, folder)
      openConversation(id)
    },
    [pinned, handleProjectAdded, createNew, setWorkingDir, openConversation],
  )

  // The shortcuts reach the pane through the request bus (App dispatches
  // them); a pinned pane leaves the global chat's dialogs alone, and of two
  // unpinned ones only the lead (the one used last) answers.
  useEffect(
    () =>
      pinned
        ? undefined
        : onChatDialogRequest((dialog) => {
            if (ownKey !== undefined && !isChatPaneLead(ownKey)) return
            startNewChatRef.current[dialog]()
          }),
    [pinned, ownKey],
  )

  const { turnIntoProject, turnIntoProjectDialog } = useTurnIntoProject(
    conversationRecords ?? conversations,
    moveChatsToProject,
  )

  // The keys that go to another chat, answered like the dialogs above.
  const moveRef = useRef({ displayedId, handleSelect })
  useEffect(() => {
    moveRef.current = { displayedId, handleSelect }
  })
  useEffect(
    () =>
      pinned
        ? undefined
        : onChatMoveRequest((move) => {
            if (ownKey !== undefined && !isChatPaneLead(ownKey)) return
            const listed = conversationsRef.current
            const { displayedId: openId, handleSelect: open } = moveRef.current
            const next = chatForMove(
              move,
              openId ?? null,
              chatOrder(openId ?? undefined) ??
                orderWithoutList(orderSeen.current, listed),
              listed,
            )
            // The open one too: a narrow pane may be on its list.
            if (next !== null) open(next)
          }),
    [pinned, ownKey],
  )
  // A project was added: the chat it was picked for goes there with all that
  // is written in it, else a new one starts there. Handled a render later,
  // when the panel knows the project too.
  const [projectChat, setProjectChat] = useState<ProjectChatRequest | null>(
    null,
  )
  useEffect(
    () =>
      pinned
        ? undefined
        : onProjectChatRequest((request) => {
            if (ownKey === undefined || isChatPaneLead(ownKey))
              setProjectChat(request)
          }),
    [pinned, ownKey],
  )
  useEffect(() => {
    if (!projectChat) return
    setProjectChat(null)
    const { folder, chatId } = projectChat
    const chat =
      chatId === undefined ? undefined : unsentChat(conversations, chatId)
    if (!chat) {
      handleProjectAdded(folder)
      return
    }
    showInPane(chat.id)
    setWorkingDir(chat.id, folder)
    askProjectRef.current?.check(chat.id, folder)
    saveNewChatNoProject(false)
    setNarrowView('chat')
  }, [
    projectChat,
    conversations,
    handleProjectAdded,
    showInPane,
    setWorkingDir,
  ])

  const handleBack = useCallback(() => {
    setNarrowView('list')
  }, [])

  const performRemoval = useCallback(
    async (target: RemovalPreview, silent = false) => {
      if (removalWaitRef.current) return
      const wait = new AbortController()
      removalWaitRef.current = wait
      setRemovalPending(true)
      setRemovalError(null)
      try {
        await remove(target.id, { signal: wait.signal })
        if (!wait.signal.aborted) setPendingRemoval(null)
      } catch (error) {
        if (!wait.signal.aborted) {
          // Empty chats skip confirmation, not error reporting or safe retry.
          if (silent) setPendingRemoval(target)
          setRemovalError(errText(error))
        }
      } finally {
        if (removalWaitRef.current === wait) {
          removalWaitRef.current = null
          setRemovalPending(false)
        }
      }
    },
    [remove],
  )

  const requestRemoval = useCallback(
    async (id: string) => {
      if (removalWaitRef.current || previewWaitRef.current) return
      const conversation = openable.find((item) => item.id === id)
      if (!conversation) {
        // Already gone (e.g. session::on-deleted): drop only this id's stale
        // preview error so its alert and Try again cannot stick around.
        setPreviewError((current) => (current?.id === id ? null : current))
        return
      }
      const request = Symbol(id)
      previewWaitRef.current = request
      setCheckingRemoval(true)
      setPreviewError(null)
      setRemovalError(null)
      try {
        const preview = await getRemovalPreview(conversation)
        if (previewWaitRef.current !== request) return
        previewWaitRef.current = null
        setCheckingRemoval(false)
        if (preview.empty) {
          await performRemoval(preview, true)
        } else {
          setPendingRemoval(preview)
        }
      } catch (error) {
        if (previewWaitRef.current !== request) return
        previewWaitRef.current = null
        setCheckingRemoval(false)
        setPreviewError({ id, message: errText(error) })
      }
    },
    [openable, performRemoval],
  )

  const removeFromList = useStableCallback(requestRemoval)
  // The servers a chat leaves behind: said when it is archived, asked about
  // when it is deleted.
  const leftServers = useLeftServers(conversations)
  const { ofDeleted, lookBeforeDelete, atDelete } = leftServers
  const pendingRemovalId = pendingRemoval?.id
  useEffect(
    () => lookBeforeDelete(pendingRemovalId),
    [lookBeforeDelete, pendingRemovalId],
  )

  const cancelRemoval = useCallback(() => {
    if (removalWaitRef.current) return
    setPendingRemoval(null)
    setRemovalError(null)
  }, [])

  // The dialog stays open (busy) until the deletion is confirmed, and says
  // why when it isn't; its confirm control then tries again.
  const confirmRemoval = useCallback(async () => {
    const target = pendingRemoval
    if (!target || removalWaitRef.current) return
    const wait = new AbortController()
    removalWaitRef.current = wait
    setRemovalPending(true)
    setRemovalError(null)
    const afterDelete = atDelete(target)
    try {
      await remove(target.id, { signal: wait.signal })
      afterDelete(true)
    } catch (error) {
      afterDelete(false)
      if (!wait.signal.aborted) {
        throw new Error(`The deletion wasn't confirmed: ${errText(error)}`)
      }
    } finally {
      if (removalWaitRef.current === wait) {
        removalWaitRef.current = null
        setRemovalPending(false)
      }
    }
  }, [pendingRemoval, remove, atDelete])

  const removalAction = pendingRemoval?.hasRunningWork
    ? 'Stop and delete'
    : 'Delete'
  const removalProgress = pendingRemoval?.hasRunningWork
    ? 'Stopping and deleting…'
    : 'Deleting…'

  // Narrow: one page at a time — the session list, or the open chat.
  // With no active conversation the list is the only meaningful page.
  const showList =
    !pinned &&
    (!narrow || narrowView === 'list' || !(displayedConversation || savedEnd))
  // A finished chat a live observer will notify reads as waiting, not idle.
  // An empty new chat says what waits too, also where the list is away.
  const mayBeNew =
    displayedConversation !== undefined &&
    displayedConversation !== null &&
    !displayedConversation.started &&
    !displayedConversation.parentId
  const showsWaiting = showList || mayBeNew
  const observerWaiting = useObserverWaiting(backend, showsWaiting)
  // Title actions need approval and archive checks with the list away too.
  const hasTitleMenu =
    !!displayedConversation &&
    !displayedConversation.draft &&
    !isChildSession(displayedConversation) &&
    displayedConversation.sessionMetadata?.read_only !== true
  const joinsState =
    showsWaiting ||
    (hasTitleMenu &&
      (!realBackend || chatCaps.needsYou) &&
      (snoozing.available ||
        settling.available ||
        archivedConversations.available === true))
  const needs = useNeedsYou(backend, joinsState)
  // One that goes on by itself didn't fail, so its snooze holds. An archived
  // chat doesn't go on, whatever it waits for.
  const limitWaits = useLimitWaits(joinsState)
  const listedConversations = useConversationsWithNeeds(
    useConversationsWithWaiting(
      useConversationsWithLimitWaits(
        useConversationsWithLinkReadings(
          conversations,
          realBackend && showList,
        ),
        limitWaits,
        chatSettings.carryOn === true,
      ),
      observerWaiting,
    ),
    needs,
  )
  const archivedChats = useConversationsWithNeeds(
    useConversationsWithWaiting(archivedConversations.chats, observerWaiting),
    needs,
  )
  const belowArchived = useConversationsWithNeeds(
    useConversationsWithWaiting(archivedConversations.below, observerWaiting),
    needs,
  )
  const archive = useMemo(
    () => ({
      ...archivedConversations,
      chats: archivedChats,
      below: belowArchived,
    }),
    [archivedConversations, archivedChats, belowArchived],
  )
  // Under the last visit's rows: what was started since, less what is gone.
  const sidebarConversations = useMemo(() => {
    if (!savedList) return listedConversations
    const since = listedConversations.filter((each) => !each.draft)
    const known = new Set(since.map((each) => each.id))
    return [
      ...since,
      ...savedList.conversations.filter(
        ({ id }) => !known.has(id) && !missingConversationIds.has(id),
      ),
    ]
  }, [savedList, listedConversations, missingConversationIds])
  const showChat =
    pinned ||
    !narrow ||
    (narrowView === 'chat' && Boolean(displayedConversation || savedEnd))
  // A reply or a failure that landed while the reader was elsewhere stays
  // marked until they open the chat; a phone's list is elsewhere too.
  const visibleId = waiting && savedEnd ? ownId : displayedId
  const shows = showChat && visible && visibleId ? visibleId : null
  const onScreen = useChatsOnScreen(shows)
  const wakeTime = useWakeTime(conversations)
  const woken = useWokenChats(conversations, onScreen, wakeTime)
  const asleep = useMemo(
    () => asleepChats(listedConversations, wakeTime),
    [listedConversations, wakeTime],
  )
  const openSnooze =
    displayedId === null || displayedId === undefined
      ? undefined
      : asleep.get(displayedId)
  const pins = usePinnedConversations(pinning)
  const { pinned: pinnedChats } = pins
  const settleOf = useMemo(
    () => settleViews(listedConversations, pinnedChats),
    [listedConversations, pinnedChats],
  )
  const openChat = listedConversations.find((c) => c.id === displayedId) ?? null
  const openSettle: SettleView = openChat
    ? settleOf(openChat)
    : { state: 'open' }
  const openBeside = pinned ? null : (displayedId ?? null)
  /** The open chat was put aside: on to this one, or to a new one. */
  const goOnTo = (next: string | undefined) => {
    // A phone stays on its list, as after a discarded draft.
    stayOnListRef.current = narrowView === 'list'
    const to = next ?? createNew()
    showInPane(to)
    if (next) select(next)
    return to
  }
  const snooze = useSnoozeActions({
    snoozing,
    conversations: listedConversations,
    openId: openBeside,
    onLeave: goOnTo,
  })
  const settle = useSettleActions({
    pinning,
    settling,
    snoozing,
    conversations: listedConversations,
    openId: openBeside,
    onLeave: goOnTo,
  })
  const onArchiving = useLeaveArchived({
    listed: listedConversations,
    archived: useMemo(
      () => [...archivedConversations.chats, ...archivedConversations.below],
      [archivedConversations],
    ),
    openId: openBeside,
    onLeave: goOnTo,
  })
  // From the title there may be no list beside the chat to go on in.
  const onArchivingHere = useCallback(
    (id: string, refused: Promise<boolean>) =>
      onArchiving(
        id,
        refused,
        chatOrder(id) ??
          orderWithoutList(orderSeen.current, conversationsRef.current),
      ),
    [onArchiving],
  )
  const filing = useChatListArrangement()
  const undoable = useUndoableList(
    pins,
    filing,
    archive.available === false ? undefined : archive,
    settle,
    onArchivingHere,
  )
  const [askArchive, setAskArchive] = useState<{
    id: string
    title: string
  } | null>(null)
  const archived = !openChat || filing.archivedChats.has(openChat.id)
  const groupedChats = useMemo(
    () => [...listedConversations, ...archivedChats],
    [listedConversations, archivedChats],
  )
  const groups = useGroupActions(grouping, groupedChats)
  const joins = displayedConversation?.draft
    ? draftGroups.of.get(displayedConversation.id)
    : undefined
  const handleCreateInGroup = useCallback(
    (group: ChatGroup, folder?: string) => {
      const id = createNew()
      draftGroups.set(id, group)
      if (folder) setWorkingDir(id, folder)
      showInPane(id)
      setNarrowView('chat')
    },
    [createNew, draftGroups, setWorkingDir, showInPane],
  )
  useSnoozeCommands({
    commands: pinned ? undefined : commands,
    snooze,
    // Not one in the archive, which is put aside already.
    chat: archived ? null : openChat,
    asleep: openSnooze !== undefined,
  })
  useSettleCommands({
    commands: pinned ? undefined : commands,
    settle,
    chat: archived ? null : openChat,
    view: openSettle,
  })
  const finishedUnseen = useFinishedUnseen(conversations, onScreen, reading)
  const markUnread = useMarkUnread(reading, listedConversations)
  const seenFailures = useSeenFailures(
    conversations,
    onScreen,
    connectionState === 'connected' && !conversationsLoading,
    limitWaits,
  )

  const newChat = showChat && mayBeNew
  // An empty answer while the harness starts says nothing yet.
  const needsKnown =
    !backend.listNeedsYou || chatCaps.folders || !!needs.items?.length
  const [listRead, setListRead] = useState(false)
  // A reconnect reads the list again: the rows stay meanwhile.
  if (!listRead && !conversationsLoading && !conversationsError) {
    setListRead(true)
  }
  const hasMoreChats = olderConversations?.hasMore === true
  const newChatFacts = useMemo(() => {
    // Until the list was read once nobody is taken for somebody new.
    if (!newChat || !listRead) return null
    // The list is its newest page: more behind it is somebody's as well.
    if (!hasMoreChats && !hasUsedChats(conversations)) return undefined
    // A column that is one chat's has no place to open another.
    if (pinned) return null
    return {
      conversations: listedConversations,
      finishedUnseen,
      seenFailures,
      // A backend that can't be asked has nothing to add.
      needs: !needsKnown ? undefined : backend.listNeedsYou ? needs.items : [],
      inSight: onScreen,
    }
  }, [
    newChat,
    listRead,
    hasMoreChats,
    pinned,
    conversations,
    listedConversations,
    finishedUnseen,
    seenFailures,
    backend.listNeedsYou,
    needsKnown,
    needs.items,
    onScreen,
  ])

  return (
    <div
      ref={(node) => {
        surfaceRef.current = node
        rootRef(node)
      }}
      // Leaving ends the wait for a delete, not the delete.
      {...(checkingRemoval || removalPending ? UNMOUNT_WHEN_LEFT : null)}
      className={cn(
        'chat-surface relative flex min-h-0 min-w-0 flex-1 flex-col font-inter',
        NEUTRAL_SURFACE,
      )}
      onPointerDownCapture={claimLead}
      onFocusCapture={claimLead}
    >
      <ImportConversationsDialog
        open={importOpen}
        onOpenChange={setImportOpen}
        onImported={handleSelect}
      />
      {turnIntoProjectDialog}
      {chatProjects.available ? (
        <ProjectDialogHost
          projects={chatProjects.projects}
          conversations={conversations}
        />
      ) : null}
      {/* Claude Code accounts (chat-projects §4.3.1): the picker's "Open in
          Settings", the account chip and the limit card's Other…. */}
      <ClaudeAccountsDialogHost />
      {/* Without the IDE worker no chat has a folder, so nothing to ask. */}
      {realBackend && (shellAvailable || shellLoading) ? (
        <AskProject
          ref={askProjectRef}
          conversations={conversations}
          shownId={displayedId}
          pane={surfaceRef}
          ready={shellAvailable}
          drafts={drafts}
          onWorkingDir={setWorkingDir}
          onNoProject={chooseNoProject}
          onMoveToProject={moveToProject}
          onOpenDialog={openNewChatDialog}
          onStartAnother={startAnotherChat}
        />
      ) : null}
      <CustomSnoozeDialogHost />
      <ArchiveQuestion
        waiting={askArchive && [askArchive]}
        count={1}
        onClose={() => setAskArchive(null)}
        onConfirm={() => {
          if (askArchive && askArchive.id === displayedId && !archived)
            undoable.archive(askArchive.id)
        }}
      />
      <NewChatDialog
        open={newChatOpen}
        start={newChatStart}
        onOpenChange={setNewChatOpen}
        modelOptions={modelOptions}
        catalogLoading={catalogLoading}
        onCreate={handleNewChat}
        onOpenFull={openChatUnsent}
      />
      <ConversationLoadNotice
        loading={
          conversationsLoading && connectionState === 'connected' && !savedList
        }
        error={
          conversationsError ||
          (displayedId ? conversationLoadErrors?.[displayedId] : null)
        }
        onRetry={retryConversations}
      />
      <div
        className={`flex flex-1 min-h-0 min-w-0${panelSide === 'right' ? ' flex-row-reverse' : ''}`}
      >
        {showList ? (
          <PageSidebar
            // learn-iii-conversations: tour anchor (workers/learn-iii). Do not remove.
            className={cn(
              'learn-iii-conversations bg-sidebar',
              /* The hairline where the list meets the chat. */
              'border-border',
              panelSide === 'right' ? 'border-l' : 'border-r',
            )}
            label="Chats"
            side={panelSide}
            storageKey="console:chat:conversations"
            defaultWidth={220}
            minWidth={160}
            maxWidth={420}
            collapsible
            resizable
            narrow={narrow}
            data-phone-list={narrow || undefined}
            /* The toggle ends the top row on the edge facing the chat;
 Search, the view options and New chat share its row in the sidebar. */
            togglePlacement="inner"
            /* Level with that row, which sits 6px lower than the default one. */
            toggleClassName="top-3.5"
            /* The shadcn sidebar trigger: one panel glyph for both states,
 on the edge the pane hugs, at the nav rows' 16px stroke. */
            toggleIcons={
              panelSide === 'right'
                ? { expanded: PanelRight, collapsed: PanelRight }
                : { expanded: PanelLeft, collapsed: PanelLeft }
            }
            /* No title row: Search shares the toggle's row, so the list
               starts at the top instead of under an empty band. */
            headerRow={false}
            collapsedActions={
              <IconButton
                label="New chat"
                tooltipSide={panelSide === 'left' ? 'right' : 'left'}
                onClick={(event) =>
                  event.shiftKey ? openNewChatBeside() : openNewChat()
                }
                size="sm"
              >
                <SquarePen aria-hidden />
              </IconButton>
            }
          >
            <ConversationSidebar
              conversations={sidebarConversations}
              savedAt={savedList?.savedAt}
              modelOptions={modelOptions}
              older={olderConversations}
              archive={archive}
              commands={commands}
              onArchiving={onArchiving}
              snooze={snooze}
              settle={settle}
              woken={woken}
              needsKnown={needsAreKnown(needs)}
              groups={groups}
              pinning={pinning}
              onCreateInGroup={handleCreateInGroup}
              finishedUnseen={finishedUnseen}
              onCreateInFolderOf={(chat) =>
                openChatUnsent(
                  chatInFolderOf(chat, { text: '', keepFolder: true }),
                )
              }
              onMarkUnread={reading.available ? markUnread : undefined}
              seenFailures={seenFailures}
              badgesOf={conversationBadges}
              activeId={displayedId ?? null}
              narrow={narrow}
              toggleGutter={
                narrow ? undefined : panelSide === 'right' ? 'left' : 'right'
              }
              onCreate={openNewChat}
              onCreateBeside={beside ? () => openNewChatBeside() : undefined}
              onClose={
                narrow && !pinned && displayedConversation
                  ? () => {
                      setOpened(({ id }) => ({ id, caret: true }))
                      setNarrowView('chat')
                    }
                  : undefined
              }
              onAddProject={() => requestPaletteOpen({ page: 'add-project' })}
              onCreateInProject={handleProjectAdded}
              onImport={() => setImportOpen(true)}
              onSelect={handleSelect}
              onDropFiles={(id, files) => {
                // Open in another pane, it has them there: a second composer
                // here would not.
                if (!attachToChat(id, files)) handleSelect(id)
              }}
              onRename={rename}
              onRemove={removeFromList}
              onArchived={leftServers.afterArchive}
              onDiscardDraft={handleDiscardDraft}
              chatProjects={
                chatProjects.available && chatProjects.loaded
                  ? chatProjects.projects
                  : undefined
              }
              defaultFolder={defaultFolder}
              onSaveDetails={saveDetails}
              onMoveToProject={moveToProject}
              sharedFolders={sharedFolders}
              onTurnIntoProject={turnIntoProject}
              onEditProject={(projectId) => requestProjectDialog({ projectId })}
              workingDirEnabled={realBackend && shellAvailable}
            />
          </PageSidebar>
        ) : null}

        {showChat && !pinned ? (
          <BackgroundNotices
            openId={displayedConversation?.id}
            onOpen={handleSelect}
          />
        ) : null}
        {showChat && waiting && savedEnd ? (
          <SavedChatPane
            end={savedEnd}
            title={
              savedList?.conversations.find((each) => each.id === ownId)
                ?.title ?? 'Chat'
            }
            onBack={narrow ? handleBack : undefined}
            onClose={onRequestClose}
            onNewChat={keepStandIn}
          />
        ) : showChat && displayedConversation ? (
          <ChatUnlessInItsWindow
            conversation={displayedConversation}
            onClose={onRequestClose}
            onBack={narrow && !pinned ? handleBack : undefined}
          >
            <ChatView
              key={displayedConversation.id}
              conversation={displayedConversation}
              backend={backend}
              modelOptions={modelOptions}
              catalogLoading={catalogLoading}
              density={density}
              visible={visible}
              // The header is the chat's title: no tab row. Chats switch from
              // the sidebar or the palette (⌘K), so the title gets the room.
              panelTitle={displayedConversation.title || 'New chat'}
              titleActions={
                hasTitleMenu &&
                (openChat || archivedChats.some((c) => c.id === displayedId))
                  ? {
                      conversations: listedConversations,
                      pinned: pinnedChats.has(displayedConversation.id),
                      archived,
                      archiveInEngine: archive.available !== false,
                      onTogglePin: undoable.pin,
                      onArchive: (id, hold) => {
                        if (hold === 'asks')
                          setAskArchive({
                            id,
                            title: displayedConversation.title,
                          })
                        else undoable.archive(id)
                      },
                      snooze,
                      asleep: openSnooze !== undefined,
                      settle,
                      view: openSettle,
                    }
                  : undefined
              }
              onRequestClose={onRequestClose}
              commands={commands}
              onBack={narrow && !pinned ? handleBack : undefined}
              onUpdateModel={setModel}
              onUpdateThinkingLevel={setThinkingLevel}
              onUpdateSpeed={setSpeed}
              onUpdateWorkingDir={setWorkingDir}
              onStartNewChat={handleNewChat}
              onOpenNewChat={openChatUnsent}
              onOpenNextChat={pinned || !realBackend ? undefined : openNextChat}
              observerWaiting={observerWaiting}
              onCreateInProject={handleCreateInProject}
              onRemove={requestRemoval}
              pinned={pinned}
              onAppendMessage={appendMessage}
              onPatchMessage={updateMessage}
              onCompactConversation={compactConversation}
              asideSide={panelSide === 'right' ? 'left' : 'right'}
              takesCaret={opened.caret}
              onUsed={waiting ? keepStandIn : undefined}
              savedEnd={savedEnd}
              newChatFacts={newChatFacts}
              onOpenChat={handleSelect}
              statusLine={
                <>
                  <UndoNoticeAway
                    here={() =>
                      ownKey === undefined
                        ? !pinned || !hasChatPane()
                        : isChatPaneLead(ownKey)
                    }
                  />
                  {openSnooze && displayedId ? (
                    <SnoozedLine
                      snooze={openSnooze}
                      onWake={(keyboard) => {
                        snooze.wake([displayedId])
                        if (keyboard)
                          requestComposerFocus(composerForSession(displayedId))
                      }}
                    />
                  ) : (openSettle.state === 'settled' ||
                      openSettle.state === 'soon') &&
                    displayedId ? (
                    <SettledLine
                      {...openSettle}
                      onReopen={(keyboard) => {
                        settle.reopen([displayedId])
                        if (keyboard)
                          requestComposerFocus(composerForSession(displayedId))
                      }}
                    />
                  ) : joins ? (
                    <p
                      data-joins-group=""
                      className="mb-1 truncate px-1 font-inter text-xs text-ink-faint"
                    >
                      In group{' '}
                      {chatGroupsOf(groupedChats).find((g) => g.id === joins.id)
                        ?.name ?? joins.name}
                    </p>
                  ) : null}
                </>
              }
            />
          </ChatUnlessInItsWindow>
        ) : !narrow || pinned || (showChat && savedEnd) ? (
          <section className="flex-1 flex flex-col min-w-0 min-h-0">
            <PageHeader title="Chat" onClose={onRequestClose} />
            {(savedList && conversationsLoading && displayedId) ||
            (pinned &&
              connectionState === 'connected' &&
              !(
                conversationId && missingConversationIds.has(conversationId)
              )) ? (
              <div
                aria-live="polite"
                className="min-h-0 flex-1 overflow-hidden"
              >
                <SavedChat end={savedEnd} />
              </div>
            ) : (
              <div className="flex-1 flex flex-col items-center justify-center gap-4">
                <div className="font-sans text-base text-ink-faint">
                  {pinned
                    ? connectionState === 'connected'
                      ? 'Chat not found.'
                      : 'Waiting for the session connection…'
                    : 'No chat selected.'}
                </div>
                {pinned ? null : (
                  <Button variant="primary" onClick={openNewChat}>
                    New chat
                  </Button>
                )}
              </div>
            )}
          </section>
        ) : null}
      </div>
      {checkingRemoval || (removalPending && !pendingRemoval) ? (
        <StatusPanel
          role="status"
          headline={checkingRemoval ? 'Checking chat…' : 'Deleting…'}
        />
      ) : null}
      {previewError ? (
        <StatusPanel
          variant="alert"
          role="alert"
          headline="Could not check this chat."
          detail={previewError.message}
          action={
            <Button
              variant="secondary"
              size="sm"
              onClick={() => void requestRemoval(previewError.id)}
            >
              Try again
            </Button>
          }
        />
      ) : null}
      {leftServers.notice}
      <ConfirmDialog
        open={pendingRemoval !== null}
        onOpenChange={(open) => {
          if (!open) cancelRemoval()
        }}
        title={`${removalAction} chat?`}
        description={
          pendingRemoval ? (
            <>
              {pendingRemoval.hasChildren
                ? 'This chat and its subagent chats will be permanently deleted.'
                : 'This chat will be permanently deleted.'}{' '}
              {pendingRemoval.hasRunningWork
                ? 'Running work will be stopped first. '
                : null}
              {pendingRemoval.parentId
                ? 'The parent will be notified, not stopped or deleted. '
                : null}
              This cannot be undone.
            </>
          ) : null
        }
        confirmLabel={removalAction}
        busyLabel={removalProgress}
        error={removalError}
        tone="danger"
        onConfirm={confirmRemoval}
      >
        {ofDeleted}
      </ConfirmDialog>
    </div>
  )
}
