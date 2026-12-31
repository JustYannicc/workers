import uiClasses from '@iii-dev/console-ui/ui-classes'
import {
  AppWindow,
  Archive,
  ArchiveRestore,
  ChevronRight,
  Ellipsis,
  FolderInput,
  GitMerge,
  Link,
  Pin,
  RefreshCw,
  X,
} from '@iii-workers/icons'
import {
  type CSSProperties,
  type DragEvent,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
  use,
  useRef,
  useState,
} from 'react'
import { useMergeFork } from '@/components/chat/merge-fork/use-merge-fork'
import { NotificationsMenu } from '@/components/notices/NotificationsMenu'
import {
  DropdownMenu,
  DropdownMenuTrigger,
} from '@/components/shadcn/dropdown-menu'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/shadcn/tooltip'
import { ChatMenuContent, ChatMenuItem } from '@/components/ui/ChatMenu'
import { Pressable } from '@/components/ui/Pressable'
import { TreeItemAction } from '@/components/ui/TreeItemAction'
import { useClockValue } from '@/hooks/use-clock-value'
import { useMediaQuery } from '@/hooks/use-media-query'
import { isChildSession } from '@/lib/archive-calls'
import type { ChatProject } from '@/lib/backend/projects'
import { useKnownChatCapabilities } from '@/lib/chat-capabilities'
import { startChatDrag } from '@/lib/chat-drag'
import { chatLink } from '@/lib/chat-link'
import { rowActivity, rowActivityLabel } from '@/lib/chat-row-activity'
import { rowStatus, spokenRowStatus } from '@/lib/chat-row-status'
import { useChatWindowEntry } from '@/lib/chat-windows-context'
import { copyTextToClipboard } from '@/lib/clipboard'
import type { ConversationDetailsDraft } from '@/lib/conversation-details'
import { CONVERSATION_KIND_TAGS } from '@/lib/conversation-view'
import { limitWaitRowWords } from '@/lib/limit-wait-words'
import { snoozedUntilText } from '@/lib/snooze-times'
import { regenerateTitle, useTitleWriting } from '@/lib/title-regeneration'
import { cn } from '@/lib/utils'
import type { Conversation, ConversationKind } from '@/types/chat'
import { ConversationMenuItems } from './ConversationMenuItems'
import { ConversationRowMenu } from './ConversationRowMenu'
import {
  COMPACT_ROW_VIEW,
  type ConversationRowView,
  conversationThread,
} from './conversation-thread'
import { ExportMenu } from './ExportMenu'
import { ListedConversations } from './listed-conversations'
import { RowDetailsDialog } from './RowDetailsDialog'
import { type RowSettleActions, RowSettleButton } from './RowSettle'
import { type RowSnoozeActions, RowSnoozeButton } from './RowSnooze'
import { SidebarThreadRow } from './thread-row/SidebarThreadRow'

export interface ConversationRowProps {
  conversation: Conversation
  active: boolean
  /** `event`: what opened it, with the keys that were held. */
  onSelect: (event?: MouseEvent | KeyboardEvent) => void
  /** Picked in the list. */
  selected?: boolean
  /** Its menu, when several are picked: for all of them. */
  selectedMenu?: () => ReactNode
  onRename: (title: string) => void
  onRemove: () => void
  /** Whether the reader pinned this chat to the top of the list. */
  pinned?: boolean
  onTogglePin?: () => void
  /**
   * Drag to rearrange (pinned chats), beside the drag into a chat every row
   * has. `dropEdge` draws where a dragged row would land.
   */
  reorder?: {
    dragging: boolean
    dropEdge?: 'before' | 'after'
    onDragStart: (event: DragEvent<HTMLDivElement>) => void
    onDragOver: (event: DragEvent<HTMLDivElement>) => void
    onDrop: (event: DragEvent<HTMLDivElement>) => void
    onDragEnd: () => void
    /** The keyboard way to rearrange: one step up or down, from the menu. */
    onMove: (step: -1 | 1) => void
    canMoveUp: boolean
    canMoveDown: boolean
  }
  /** Tree nesting level; 0 = root. Drives the shared tree indent. */
  depth?: number
  /** True when this row has nested sub-agent rows (renders a toggle caret). */
  hasChildren?: boolean
  /** True when this row's subtree is currently collapsed. */
  treeCollapsed?: boolean
  /** Some one-line row ends in a caret: those without one keep its column empty. */
  caretColumn?: boolean
  /** Toggle this row's subtree (only wired when `hasChildren`). */
  onToggleTree?: () => void
  /**
   * The kind this row is listed under, when the list mixes kinds and the
   * row needs telling apart. Omitted (or `user`) draws no tag.
   */
  kind?: ConversationKind
  /**
   * Save "Conversation details" (name, project). Absent,
   * the dialog's name is all that is saved, through `onRename`.
   */
  onSaveDetails?: (draft: ConversationDetailsDraft) => Promise<void> | void
  /** The engine's chat projects: the details' Project select. */
  projects?: readonly ChatProject[]
  /** Ask which project it moves to. */
  onMoveToProject?: () => void
  /** Make a project of its folder; absent where that can't be (`canTurnIntoProject`). */
  onTurnIntoProject?: () => void
  /** Its last turn finished while the reader was elsewhere (finished-unseen). */
  finishedUnseen?: boolean
  /** Another chat in its folder; absent when it has none. */
  onNewChatHere?: () => void
  /** Keep its last result for later; absent when there is none to keep. */
  onMarkUnread?: () => void
  /** The chat was opened since its last turn failed. */
  failureSeen?: boolean
  /** Filed under Archived. */
  archived?: boolean
  /** Archive or unarchive from the row's menu. */
  onToggleArchive?: () => void
  /** Why it can't be archived by itself (`ArrangeMenuItems`). */
  archivedWith?: string
  /** Putting it to sleep and waking it; absent on an engine without snooze. */
  snooze?: RowSnoozeActions
  /** Settling it and opening it again; absent on an engine without. Its button
   *  stands where the archive's would, which is in the menu then. */
  settle?: RowSettleActions
  /** Putting it into a group and taking it out, by the menu or by drag. */
  group?: {
    grouped: boolean
    onAsk: () => void
    onLeave: (keyboard: boolean) => void
  }
  /** Dragging it to a group or a project; absent where there is none, or no
   *  pointer. */
  onDragStart?: (event: DragEvent<HTMLDivElement>) => void
  /** When it wakes, while it is asleep; absent: not by itself. */
  wakesAt?: number
  /** It woke by itself and was not opened since. */
  woke?: boolean
  /** What waits unsent in its composer: its first words, or its files. */
  unsentText?: string
  /** `keyboard`: the button had the focus, and is gone with the draft. */
  onDiscardDraft?: (keyboard: boolean) => void
  /** Files dropped on the row, for the chat's composer. */
  onDropFiles?: (files: File[]) => void
  /** How the list draws it; one line when it says nothing. */
  view?: ConversationRowView
  /** From the last visit: it can be opened, and nothing else. */
  saved?: boolean
}

/** "Open in its own window", where this browser can. */
function ChatWindowItem({ conversation }: { conversation: Conversation }) {
  const entry = useChatWindowEntry(conversation)
  if (!entry) return null
  return (
    <ChatMenuItem disabled={entry.disabled} onClick={entry.run}>
      <AppWindow aria-hidden />
      <span className="flex min-w-0 flex-col">
        {entry.label}
        {entry.hint ? (
          <span className="text-xs text-ink-faint">{entry.hint}</span>
        ) : null}
      </span>
    </ChatMenuItem>
  )
}

/**
 * A chat in the list: T3 Code's thread row, with what the list adds to it (the
 * sub-agent caret, the pin and ⋯ controls, rearranging, the details dialog).
 */
export function ConversationRow({
  conversation,
  active,
  onSelect,
  selected = false,
  selectedMenu,
  onRename,
  onRemove,
  pinned = false,
  onTogglePin,
  reorder,
  depth = 0,
  hasChildren = false,
  treeCollapsed = false,
  caretColumn = false,
  onToggleTree,
  kind,
  onSaveDetails,
  projects,
  onMoveToProject,
  onTurnIntoProject,
  finishedUnseen = false,
  onNewChatHere,
  onMarkUnread,
  failureSeen = false,
  archived = false,
  onToggleArchive,
  archivedWith,
  snooze,
  settle,
  group,
  onDragStart,
  wakesAt,
  woke = false,
  unsentText,
  onDiscardDraft,
  onDropFiles,
  view = COMPACT_ROW_VIEW,
  saved = false,
}: ConversationRowProps) {
  // "Conversation details" opens a centred dialog (the row is too narrow to
  // edit a whole title in place); the dialog hands focus back to the row.
  const [renaming, setRenaming] = useState(false)
  /* The dialog is there from its first opening on, for its way out too. */
  const [detailsUsed, setDetailsUsed] = useState(false)
  if (renaming && !detailsUsed) setDetailsUsed(true)
  const [menuOpen, setMenuOpen] = useState(false)
  /** As it opened: what it did may end the selection while it closes. */
  const [sharedMenu, setSharedMenu] = useState<ReactNode>(null)
  const [snoozeOpen, setSnoozeOpen] = useState(false)
  /* Where a right-click opened the menu; else it hangs from its ⋯. */
  const [menuAt, setMenuAt] = useState<{ x: number; y: number } | null>(null)
  const rowRef = useRef<HTMLDivElement>(null)
  const merge = useMergeFork(
    conversation,
    conversation.forkedFrom ? use(ListedConversations) : undefined,
  )

  const thread = conversationThread(conversation, {
    depth,
    finishedUnseen,
    failureSeen,
    runningSubagentCount: view.runningSubagentCount,
  })
  const activity = rowActivity(conversation, { depth, finishedUnseen })
  const carriesOn =
    activity === 'limit-wait' ? conversation.carriesOn : undefined
  const carriesOnAt = carriesOn?.untilMs
  // The time in it is worded by the clock ("tomorrow 09:00", "at 09:00").
  const waitLine = useClockValue((now) =>
    carriesOnAt === undefined
      ? ''
      : limitWaitRowWords(carriesOnAt, { now }, carriesOn?.reason).long,
  )
  const activityLabel = waitLine || rowActivityLabel(activity, conversation)
  // A failure that was looked at rests, as a finish does.
  const status =
    activity === 'error' && failureSeen ? null : rowStatus(activity)
  const { project } = view
  const asleep = snooze?.asleep === true
  const sleep = asleep ? { until: wakesAt } : undefined
  const handedOffFrom = thread.providerInstanceHistory
  const kindTag = kind ? CONVERSATION_KIND_TAGS[kind] : undefined
  const titleWriting = useTitleWriting(conversation)
  const canRegenerate =
    useKnownChatCapabilities().regenerateTitle &&
    depth === 0 &&
    !conversation.parentId &&
    !conversation.draft
  const saveDetails = (draft: ConversationDetailsDraft) =>
    onSaveDetails
      ? onSaveDetails(draft)
      : draft.title.trim() && draft.title.trim() !== conversation.title
        ? onRename(draft.title.trim())
        : undefined
  // A long press on a phone opens or scrolls, and has no chat beside the list.
  const touch = useMediaQuery('(pointer: coarse)')
  const handleDragStart = (event: DragEvent<HTMLDivElement>) => {
    // React also brings up drags begun in the row's own dialog and menu.
    if (event.target !== event.currentTarget) return
    onDragStart?.(event)
    reorder?.onDragStart(event)
    // After `reorder`, which allows only its move: a chat takes a copy.
    event.dataTransfer.effectAllowed =
      reorder || onDragStart ? 'copyMove' : 'copy'
    startChatDrag(event.dataTransfer, conversation.id)
  }

  /* Pin and archive are hover shortcuts for a pointer; touch reaches them
     through the menu. A pinned chat's pin stands beside its title instead. On
     one line the title keeps its half of a narrow list, where a careless click
     lands, so pinning is only in the menu there. */
  const card = view.variant === 'card'
  const pinShortcut =
    card && onTogglePin && !pinned ? (
      <Tooltip>
        <TooltipTrigger
          render={
            <TreeItemAction
              data-row-pin=""
              data-pointer="fine"
              aria-label={`pin ${conversation.title}`}
              onClick={onTogglePin}
            >
              <Pin aria-hidden />
            </TreeItemAction>
          }
        />
        <TooltipContent side="bottom" sideOffset={8}>
          Pin
        </TooltipContent>
      </Tooltip>
    ) : null

  const archiveLabel = archived ? 'Unarchive' : 'Archive'
  const ArchiveIcon = archived ? ArchiveRestore : Archive
  /* A third button beside the caret of its sub-agents reaches the middle of a
     line: there archiving is only in the menu. */
  const archiveFits = card || !hasChildren || !snooze
  const archiveShortcut =
    onToggleArchive && archiveFits && (!settle || archived) ? (
      <Tooltip>
        <TooltipTrigger
          render={
            <TreeItemAction
              data-pointer="fine"
              aria-label={`${archiveLabel.toLowerCase()} ${conversation.title}`}
              onClick={onToggleArchive}
            >
              <ArchiveIcon aria-hidden />
            </TreeItemAction>
          }
        />
        <TooltipContent side="bottom" sideOffset={8}>
          {archiveLabel}
        </TooltipContent>
      </Tooltip>
    ) : null

  const controls = saved ? null : (
    // biome-ignore lint/a11y/noStaticElementInteractions lint/a11y/useKeyWithClickEvents: a propagation boundary around the row's buttons and their menu, not a control; keys go on to the app's shortcuts.
    <span
      className="inline-flex items-center gap-1"
      onClick={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.stopPropagation()}
    >
      {pinShortcut}
      {snooze ? (
        <RowSnoozeButton
          {...snooze}
          title={conversation.title}
          open={snoozeOpen}
          onOpenChange={setSnoozeOpen}
        />
      ) : null}
      {settle && archiveFits ? (
        <RowSettleButton {...settle} title={conversation.title} />
      ) : null}
      {archiveShortcut}
      <DropdownMenu
        open={menuOpen}
        onOpenChange={(open) => {
          if (open) {
            setMenuAt(null)
            setSharedMenu(selectedMenu?.() ?? null)
          }
          setMenuOpen(open)
        }}
      >
        <Tooltip>
          <TooltipTrigger
            render={
              /* The menu trigger is the one action that survives on
                     touch, so it carries the 48px coarse-pointer target. */
              <DropdownMenuTrigger
                render={<TreeItemAction touch />}
                aria-label={`more actions for ${conversation.title}`}
              >
                <Ellipsis aria-hidden />
              </DropdownMenuTrigger>
            }
          />
          <TooltipContent side="bottom" sideOffset={8}>
            More
          </TooltipContent>
        </Tooltip>
        <ChatMenuContent
          anchor={
            menuAt
              ? {
                  getBoundingClientRect: () =>
                    new DOMRect(menuAt.x, menuAt.y, 0, 0),
                }
              : undefined
          }
          align={menuAt ? 'start' : 'end'}
          sideOffset={menuAt ? 0 : 6}
          data-row-menu=""
          className="min-w-44"
        >
          {sharedMenu ?? (
            <ConversationMenuItems
              projectId={conversation.projectId}
              onOpenDetails={() => setRenaming(true)}
              onTurnIntoProject={onTurnIntoProject}
              keys={active && !isChildSession(conversation)}
              pinned={pinned}
              onTogglePin={onTogglePin}
              afterPin={
                <>
                  <ChatWindowItem conversation={conversation} />
                  <ConversationRowMenu
                    onNewChatHere={onNewChatHere}
                    onMarkUnread={onMarkUnread}
                    snooze={snooze}
                    settle={settle}
                    group={group}
                  />
                  {depth === 0 ? (
                    <NotificationsMenu sessionId={conversation.id} />
                  ) : null}
                </>
              }
              move={reorder}
              archived={archived}
              onToggleArchive={onToggleArchive}
              archivedWith={archivedWith}
              afterArrange={
                /* A draft has nothing to take along yet. */
                conversation.draft ? null : (
                  <ExportMenu
                    conversation={conversation}
                    hasSubagents={hasChildren}
                  />
                )
              }
              beforeRemove={
                (!card || view.touch) && unsentText && onDiscardDraft ? (
                  <ChatMenuItem
                    onClick={(event) => onDiscardDraft(event.detail === 0)}
                  >
                    <X aria-hidden />
                    Discard draft
                  </ChatMenuItem>
                ) : null
              }
              onRemove={onRemove}
            >
              {onMoveToProject && depth === 0 ? (
                <ChatMenuItem onClick={onMoveToProject}>
                  <FolderInput aria-hidden />
                  Move to project…
                </ChatMenuItem>
              ) : null}
              {canRegenerate ? (
                <ChatMenuItem
                  disabled={titleWriting}
                  onClick={() => void regenerateTitle(conversation.id)}
                >
                  <RefreshCw aria-hidden />
                  {titleWriting ? 'Regenerating…' : 'Regenerate title'}
                </ChatMenuItem>
              ) : null}
              {conversation.draft ? null : (
                <ChatMenuItem
                  onClick={() =>
                    void copyTextToClipboard(chatLink(conversation.id))
                  }
                >
                  <Link aria-hidden />
                  Copy link
                </ChatMenuItem>
              )}
              {merge ? (
                <ChatMenuItem onClick={merge.request}>
                  <GitMerge aria-hidden />
                  {merge.label}
                </ChatMenuItem>
              ) : null}
            </ConversationMenuItems>
          )}
        </ChatMenuContent>
      </DropdownMenu>
    </span>
  )

  const caret = hasChildren ? (
    <Pressable
      className={uiClasses.treeItemCaret}
      data-leads={card || undefined}
      data-touch={view.touch || undefined}
      aria-expanded={!treeCollapsed}
      aria-label={treeCollapsed ? 'expand sub-agents' : 'collapse sub-agents'}
      onClick={(e) => {
        e.stopPropagation()
        onToggleTree?.()
      }}
    >
      <ChevronRight aria-hidden />
    </Pressable>
  ) : caretColumn && !card && !view.touch ? (
    <span
      aria-hidden
      // The controls need its room; what it lines up is hidden then.
      className={cn(uiClasses.treeItemCaret, 'group-hover/sidebar-row:hidden')}
      data-caret-placeholder=""
    />
  ) : null

  return (
    <div
      className="conversation-thread"
      style={{ '--iii-ui-tree-depth': depth } as CSSProperties}
      data-depth={depth}
    >
      {reorder ? <span aria-hidden className="reorder-grip" /> : null}
      <SidebarThreadRow
        thread={thread}
        variant={view.variant}
        signOnly={depth > 0}
        layout={view.layout}
        touch={view.touch}
        project={project}
        underProject={view.underProject}
        providerEntryByInstanceId={view.providers}
        isActive={active}
        titleWriting={titleWriting}
        isSelected={selected}
        isPinned={pinned}
        // Filed away, or a sub-agent that is done for now: quieter than the rest.
        isSettled={
          archived || settle?.state === 'settled' || activity === 'inactive'
        }
        snooze={sleep}
        hasWoken={woke}
        unsentDraft={unsentText}
        pullRequestBadge={view.badges?.pullRequests}
        issueBadge={view.badges?.issues}
        pullRequestList={view.badges?.pullRequestList}
        modelLabel={view.modelLabel}
        agentName={conversation.agentProfile?.name}
        groupName={view.groupName}
        statusDetail={
          activity === 'idle' || activity === 'inactive'
            ? undefined
            : activityLabel
        }
        onThreadClick={onSelect}
        onStartRename={saved ? undefined : () => setRenaming(true)}
        onUnpin={onTogglePin}
        onDiscardDraft={onDiscardDraft}
        onContextMenu={(e) => {
          if (saved) return
          e.preventDefault()
          // The keyboard's menu key has no place of its own.
          setMenuAt(
            e.clientX || e.clientY ? { x: e.clientX, y: e.clientY } : null,
          )
          setSharedMenu(selectedMenu?.() ?? null)
          setMenuOpen(true)
        }}
        onFileDropThreads={onDropFiles}
        controls={controls}
        controlsHeld={menuOpen || snoozeOpen}
        tag={
          kindTag ? (
            <span
              className="shrink-0 rounded-xs bg-surface px-1 font-mono text-meta text-ink-ghost"
              title={kindTag.title}
            >
              {kindTag.label}
            </span>
          ) : null
        }
        caret={caret}
        surfaceRef={rowRef}
        surfaceProps={{
          // The name stays `open <title>` (how people and tests find a chat);
          // what else the row says is its description, read after the name.
          'aria-label': `open ${conversation.title}`,
          'aria-description':
            [
              selected ? 'selected' : null,
              sleep ? snoozedUntilText(sleep.until) : null,
              settle?.state === 'settled' ? 'settled' : null,
              settle?.state === 'soon' ? settle.note : null,
              status ? spokenRowStatus(status, activityLabel) : null,
              woke && !status && !sleep ? 'woke from snooze' : null,
              project && !view.underProject ? `in ${project.name}` : null,
              view.groupName ? `in the group ${view.groupName}` : null,
              view.harnessName ? `on ${view.harnessName}` : null,
              view.badges?.label || null,
              unsentText ? `not sent: ${unsentText}` : null,
              handedOffFrom.length > 0
                ? `handed off from ${handedOffFrom
                    .map((id) => view.providers.get(id)?.name ?? id)
                    .join(', ')}`
                : null,
            ]
              .filter(Boolean)
              .join(', ') || undefined,
          // The title is a heading the model writes after the first ask, so
          // tests (the published quickstart) find a chat by its session id.
          'data-conversation-id': conversation.id,
          'aria-busy': titleWriting || undefined,
          'data-menu-open': menuOpen || undefined,
          'data-pinned': pinned || undefined,
          'data-archived': archived || undefined,
          'data-asleep': asleep || undefined,
          'data-depth': depth,
          'data-activity': activity,
          'data-dragging': reorder?.dragging || undefined,
          'data-drop': reorder?.dropEdge,
          draggable:
            !saved &&
            !renaming &&
            (reorder !== undefined || onDragStart !== undefined || !touch),
          onDragStart: saved ? undefined : handleDragStart,
          // Coming in counts as moving: after it a pointer can rest, and let go.
          onDragEnter: reorder?.onDragOver,
          onDragOver: reorder?.onDragOver,
          onDrop: reorder?.onDrop,
          onDragEnd: reorder?.onDragEnd,
          onKeyDown: (e) => {
            // ⌥↑ / ⌥↓ moves the chat, as Move up / Move down in its menu do.
            if (!reorder || !e.altKey) return
            if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return
            e.preventDefault()
            const step = e.key === 'ArrowUp' ? -1 : 1
            if (step < 0 ? reorder.canMoveUp : reorder.canMoveDown) {
              reorder.onMove(step)
              // The row re-renders in its new place; keep the focus on it.
              requestAnimationFrame(() => rowRef.current?.focus())
            }
          },
        }}
      />
      {detailsUsed ? (
        <RowDetailsDialog
          open={renaming}
          conversation={conversation}
          onOpenChange={setRenaming}
          onSave={saveDetails}
          returnFocusTo={rowRef}
          projects={depth === 0 ? projects : undefined}
        />
      ) : null}
      {merge?.dialog}
    </div>
  )
}
