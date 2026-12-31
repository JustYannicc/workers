import { formatRelative } from '@iii-dev/console-ui/format'
import { useDateTimeFormat } from '@iii-dev/console-ui/hooks'
import uiClasses from '@iii-dev/console-ui/ui-classes'
import {
  ChevronDown,
  ChevronRight,
  ChevronsUp,
  ChevronUp,
  CircleCheck,
  Copy,
  EllipsisVertical,
  ExternalLink,
  Eye,
  EyeOff,
  FileCode,
  FileDiff,
  FileIcon,
  FileSpreadsheet,
  FileText,
  FolderOpen,
  GitBranch,
  GitPullRequest,
  GitPullRequestCreate,
  GitPullRequestDraft,
  Globe,
  ImageIcon,
  Layers,
  Plus,
  SlidersHorizontal,
  SquareTerminal,
  Ticket,
  TriangleAlert,
  X,
} from '@iii-workers/icons'
import {
  Fragment,
  type MouseEvent,
  type ReactNode,
  type RefObject,
  useCallback,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import { observerDisplayName } from '@/components/observer-activity/model'
import { FolderGlyph } from '@/components/projects/ProjectDot'
import { MergeWhenReadyItem } from '@/components/pull-request/MergeWhenReadyItem'
import {
  useEngineRows,
  useReadOnOpen,
} from '@/components/pull-request/use-read-on-open'
import { Button } from '@/components/shadcn/button'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/shadcn/tooltip'
import { ConfirmDialog } from '@/components/ui/ConfirmDialog'
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/DropdownMenu'
import { EmptyState } from '@/components/ui/EmptyState'
import {
  ImageThumbnailButton,
  ImageViewer,
  useImageViewer,
} from '@/components/ui/ImageViewer'
import { LiveRegion } from '@/components/ui/LiveRegion'
import { ObserverIcon } from '@/components/ui/ObserverIcon'
import { Pressable } from '@/components/ui/Pressable'
import { Skeleton } from '@/components/ui/Skeleton'
import { StatusDot } from '@/components/ui/StatusDot'
import { StatusPanel } from '@/components/ui/StatusPanel'
import { TreeItemAction } from '@/components/ui/TreeItemAction'
import { useChatLimits } from '@/hooks/use-chat-limits'
import { useChatProjects } from '@/hooks/use-chat-projects'
import { useChecksOfEach } from '@/hooks/use-checks'
import { useContextSnapshot } from '@/hooks/use-context-snapshot'
import { useDocumentVisible } from '@/hooks/use-document-visible'
import { useFolderChanges } from '@/hooks/use-folder-changes'
import { useGhRunner } from '@/hooks/use-gh-runner'
import { useLazyAttachment } from '@/hooks/use-lazy-attachment'
import { useLinkedItems } from '@/hooks/use-linked-items'
import { useLiveAnnouncer } from '@/hooks/use-live-announcer'
import { useLiveChecks } from '@/hooks/use-live-checks'
import { LiveText } from '@/hooks/use-live-text'
import {
  type ChatWatch,
  useWatches,
  WATCH_IS_OFF,
  WATCH_UNSURE,
} from '@/hooks/use-watches'
import { useWebLink } from '@/hooks/use-web-link'
import {
  type AutoFixSeen,
  autoFixBaseline,
  autoFixState,
  ghViewer,
  readPrActivity,
} from '@/lib/auto-fix'
import type { ContextItems } from '@/lib/backend/context-items'
import {
  firedGhostRow,
  type SessionObserverInfo,
} from '@/lib/backend/observers'
import { NO_PROJECT } from '@/lib/backend/projects'
import {
  type ChatFile,
  capRows,
  collectChatFiles,
  collectChatImageSources,
  collectChatLinks,
  collectChatTickets,
  createPullRequestPrompt,
  dismissedPullRequests,
  type GitFileChange,
  type GitSummary,
  ghSource,
  isDefaultBranch,
  isOver,
  type KanbanBoard,
  keepUnread,
  keptRow,
  linkSourceMessages,
  NO_ANSWER,
  NOT_YET,
  overByNow,
  type PullRequestAction,
  type PullRequestRef,
  type PullRequestRow,
  pullRequestKey,
  readGitSummary,
  readKanbanBoard,
  readPullRequests,
  runPullRequestAction,
  type SideChatRow,
  type TicketRow,
  ticketRows,
  withCounts,
  withEngineChecks,
} from '@/lib/chat-aside'
import { useKnownChatCapabilities } from '@/lib/chat-capabilities'
import { copyTextToClipboard } from '@/lib/clipboard'
import {
  allSectionsHidden,
  moveSection,
  PROJECT_ITEMS,
  type ProjectItemId,
  sectionSource,
  useContextSections,
  useFoldedGroups,
  useHiddenSections,
} from '@/lib/context-groups'
import { errText } from '@/lib/errors'
import { openChatFile } from '@/lib/file-navigation'
import { getIiiClient, type IIIConnectionState } from '@/lib/iii-client'
import { keepsOwnMenu } from '@/lib/keeps-own-menu'
import { sharedSource } from '@/lib/known-checks'
import {
  githubPullRequest,
  githubPullRequestId,
  isPageOf,
  LINKED_PR_LIMIT,
  linkErrorText,
  linkedPullRequests,
  linkHolder,
  newestOpenFirst,
  unlinkItem,
} from '@/lib/linked-items'
import { mergeWhenReady } from '@/lib/merge-when-ready'
import {
  mayBeItem,
  openItemHere,
  useNeedsOpener,
  WhenItemOpens,
} from '@/lib/open-item'
import { openLink } from '@/lib/open-link'
import { requestPanelOpen } from '@/lib/panel-context'
import {
  builtOn,
  pullRequestButton,
  whyNoLonger,
  whyOld,
} from '@/lib/pull-request-button'
import { checksLabel } from '@/lib/pull-request-checks'
import { watchedPullRequests } from '@/lib/pull-request-events'
import { useRunningServers } from '@/lib/running-servers'
import { entryIdOfMessage } from '@/lib/sessions/entry-mapper'
import { requestChatMessageFocus } from '@/lib/trace-links'
import {
  type RegisteredContextSection,
  useExtContextSections,
} from '@/lib/ui-slots'
import { cn } from '@/lib/utils'
import { isWatchEvent } from '@/lib/watches'
import type { Attachment, Conversation, SystemMessage } from '@/types/chat'
import type {
  ContextSectionObserver,
  ContextSectionSummary,
} from '@/types/injectable-ui'
import {
  downloadStoredAttachment,
  formatSize,
  isLazyImage,
} from './AttachmentChip'
import { resolveSubagentAppearance } from './active-subagents'
import { ChecksDot } from './ChecksMark'
import { ContextTrackingBody, useContextTracking } from './ContextTracking'
import { ChecklistGroups } from './checklist/ChecklistDock'
import {
  checklistProgress,
  checklistTitle,
  type FinishedChecklist,
} from './checklist/checklist'
import {
  attachmentSize,
  copyLinkEntry,
  fileIconFor,
  type GridImage,
  ImageGrid,
  ItemMenu,
  type ItemMenuEntry,
  menuIcons,
  shareEntry,
} from './context-items-rows'
import {
  deltaClassName,
  Row,
  type RowProps,
  Section,
  SectionMover,
  ShowMore,
} from './context-panel-parts'
import { DirectoryPicker, type FolderPickerProps } from './DirectoryPicker'
import { focusProjectControl } from './folder-request'
import type { ReadPullRequest } from './LinkItemDialog'
import { agentRows, deriveLineage } from './lineage/lineage-tree'
import { ThreadRelationshipsPanel } from './lineage/ThreadRelationshipsControl'
import {
  LinkedItemMenu,
  LinkItemButton,
  linkedItemRow,
} from './linked-item-rows'
import {
  ObserverDetailDialog,
  ObserverStatus,
  observerTrigger,
} from './ObserverDetailDialog'
import { EditorMenuItems } from './OpenInEditor'
import { PullRequestButton } from './PullRequestButton'
import { PullRequestEye, watchOf } from './PullRequestEye'
import type { ReorderTarget } from './ReorderHandle'
import { ServersSection, serversOfChat } from './ServersSection'
import { ContextWindowSection, hasLimits, LimitsSection } from './UsageSections'
import { useMergeQuestion } from './use-merge-question'
import {
  type PullRequestTask,
  usePullRequestTasks,
} from './use-pull-request-tasks'
import { WatchRow } from './WatchRow'
import { WorktreeOf } from './WorktreeOf'

const SECTION_CAP = 3
const CHECKLIST_CAP = 5
/** One row of the four-across strip: three pictures and a "+N". */
const IMAGE_CAP = 3

/** What belongs to the chat's folder: chosen with the first message, shown here. */
export interface ChatFolderChoice {
  /** Only for a chat that was started without one: it may get one, once. */
  picker?: FolderPickerProps & { disabled: boolean }
  /** The workers' controls that belong to the folder (its branch). */
  controls?: ReactNode
}

interface ChatContextPanelProps {
  conversation: Conversation
  conversations: readonly Conversation[]
  connectionState: IIIConnectionState
  /** The session's observer rows (ChatView's merged list); inactive ones are skipped. */
  observers: readonly SessionObserverInfo[]
  /**
   * What the observers did in this chat, oldest first: the events a roll-up
   * in the transcript counts. Listed even after their observer has ended.
   */
  observerEvents?: readonly SystemMessage[]
  /** The observer list has loaded: an observer missing from it has ended. */
  observersListed?: boolean
  onDisposeObserver: (observerId: string) => Promise<void> | void
  onOpenConversation: (sessionId: string) => void
  /** git is read through `shell::exec`, so the folder's state needs that worker. */
  shellAvailable: boolean
  githubAvailable: boolean
  /** The `kanban` worker is connected: the board names the tickets. */
  kanbanAvailable?: boolean
  /** The managed worktree's land is blocked on conflicts. */
  landBlocked?: boolean
  /** Whether the panel is in sight; git and GitHub are read only then. */
  active?: boolean
  /**
   * Hand the chat's agent an instruction: sent at once, or left in this
   * chat's composer for the person to send.
   */
  onAskAgent?: (text: string, send: boolean) => void
  /** What stands beside the folder; absent where the chat has none. */
  folder?: ChatFolderChoice
  /** The palette asks for the branch, until the Project section has taken it. */
  branchAsked?: boolean
  onBranchAsked?: (asked: boolean) => void
  /** Open a new chat that works in this chat's folder, a worktree included. */
  onNewChatHere?: () => void
  /** List a dismissed pull request again (`repo#number`). */
  onRestorePullRequest?: (key: string) => void
  /**
   * Open a new chat with this text in its composer and a git worktree of its
   * own. Absent where the harness makes none: two chats that switch branches
   * can't share a folder.
   */
  onNewChatWith?: (text: string) => void
  /** Stop listing a pull request in this chat's panel (`repo#number`). */
  onDismissPullRequest?: (key: string) => void
  /** Start (a baseline) or stop (null) auto-fix on a PR (`repo#number`). */
  onAutoFixChange?: (key: string, seen: AutoFixSeen | null) => void
  /**
   * What the engine lists for this conversation (`harness::context-items`,
   * chat-projects D10). Absent or null: the pane parses the transcript it
   * has loaded, as before.
   */
  items?: ContextItems | null
  /** The checklists the agent finished, newest first: the Checklists section. */
  finishedChecklists?: readonly FinishedChecklist[]
  /**
   * "Show in conversation": land the transcript on an entry (the engine's
   * lists) or on a loaded row (the local parse).
   */
  onShowInConversation?: (target: {
    entryId?: string
    messageId?: string
  }) => void
  /** Open the list of what the panel shows: at the pointer, or at a button. */
  onChooseSections?: (at: { x: number; y: number }) => void
  /** The sections and rows with nothing to show right now, for that list. */
  onEmptySections?: (ids: ReadonlySet<string>) => void
  /** The phone drawer: the filter chips under the header. */
  phone?: boolean
  /**
   * The engine's side chats (chat-projects §2.3): rows of Related chats, with
   * "+ New". Absent: none there (the pane's own side chat tab).
   */
  sideChats?: {
    rows: readonly SideChatRow[]
    onOpen: (id: string) => void
    onNew: () => void
    onKeep: (id: string) => void
    onDelete: (id: string) => void
    /** A side chat is being opened: "+ New" waits. */
    opening?: boolean
  }
}

/** A link row, from the engine or the local parse. */
interface LinkRow {
  url: string
  host: string
  /** The Markdown link text, when the engine has one. */
  title?: string
  entryId?: string
  messageId?: string
  /** The sub-agent conversation `entryId` is in, when only it fetched the link. */
  sessionId?: string
}

/** The phone drawer's filter chips (§1.3.6), and the sections each shows. */
type ContextFilter =
  | 'all'
  | 'checklists'
  | 'subagents'
  | 'prs'
  | 'links'
  | 'attachments'
  | 'images'
  | 'servers'

const COMMON_SECTIONS: readonly Exclude<ContextFilter, 'all'>[] = [
  'checklists',
  'subagents',
  'prs',
  'links',
  'attachments',
  'images',
  'servers',
]

const FILTER_LABELS: Record<Exclude<ContextFilter, 'all'>, string> = {
  checklists: 'Lists',
  subagents: 'Chats',
  prs: 'PRs',
  links: 'Links',
  attachments: 'Files',
  images: 'Images',
  servers: 'Servers',
}

const PR_STATE_LABEL: Record<PullRequestRow['state'], string> = {
  open: 'Open',
  draft: 'Draft',
  merged: 'Merged',
  closed: 'Closed',
}

/** The pull request icon's tint by state (open, merged, closed; a draft stays quiet). */
const PR_STATE_COLOR: Record<PullRequestRow['state'], string | undefined> = {
  open: 'green',
  draft: undefined,
  merged: 'purple',
  closed: 'rose',
}

function openSourceControl(cwd: string) {
  requestPanelOpen({ pageId: 'ide', context: { type: 'source-control', cwd } })
}

/** Not from another control inside of it. */
function isOwn({ target, currentTarget }: MouseEvent<HTMLElement>): boolean {
  const control = (target as Element).closest('button, a, [role="menuitem"]')
  return control === null || control === currentTarget
}

function basename(path: string): string {
  const trimmed = path.replace(/\/+$/, '')
  return trimmed.slice(trimmed.lastIndexOf('/') + 1) || trimmed
}

function parentDir(path: string): string {
  const trimmed = path.replace(/\/+$/, '')
  return trimmed.slice(0, trimmed.lastIndexOf('/')) || '/'
}

/**
 * The conversation's working context: its folder and branch, pull requests,
 * sub-agents, observers and the links it mentions. A section with nothing to
 * show is left out; a long one shows its first rows and a "Show N more".
 */
export function ChatContextPanel({
  conversation,
  conversations,
  connectionState,
  observers,
  observerEvents = [],
  observersListed = false,
  onDisposeObserver,
  onOpenConversation,
  shellAvailable,
  githubAvailable,
  kanbanAvailable = false,
  landBlocked,
  active = true,
  onAskAgent,
  folder,
  branchAsked = false,
  onBranchAsked,
  onNewChatHere,
  onRestorePullRequest,
  onNewChatWith,
  onDismissPullRequest,
  onAutoFixChange,
  items = null,
  finishedChecklists = [],
  onShowInConversation,
  onChooseSections,
  onEmptySections,
  phone = false,
  sideChats,
}: ChatContextPanelProps) {
  'use no memo' // the dates in it follow the format setting
  useDateTimeFormat()
  const [filter, setFilter] = useState<ContextFilter>('all')
  const workingDir = conversation.workingDir ?? null
  const projectFolded = useFoldedGroups().has('project')
  const folderRowRef = useRef<HTMLDivElement>(null)
  // A phone's filter chip may leave the Project section out.
  useEffect(() => {
    if (branchAsked) setFilter('all')
  }, [branchAsked])
  const order = useContextSections()
  const hiddenSections = useHiddenSections()
  const documentVisible = useDocumentVisible()
  const inSight = active && documentVisible
  const [expanded, setExpanded] = useState<Record<string, boolean>>({})
  const toggle = (key: string) =>
    setExpanded((current) => ({ ...current, [key]: !current[key] }))
  // Finished checklists unfolded by hand, by `finishedAt`; the newest starts open.
  const [listOpen, setListOpen] = useState<Record<number, boolean>>({})

  // git, re-read when a turn ends (status changes) and when the window
  // regains focus: that is when the folder has most likely changed.
  const [git, setGit] = useState<{
    dir: string
    summary: GitSummary | null
  } | null>(null)
  const [focusTick, setFocusTick] = useState(0)
  useEffect(() => {
    const onFocus = () => setFocusTick((tick) => tick + 1)
    window.addEventListener('focus', onFocus)
    return () => window.removeEventListener('focus', onFocus)
  }, [])
  // And when the folder's files or repository change (the ide worker's
  // watch): a file created or edited from a shell, an editor or the agent
  // shows while the panel is open, not only after it is collapsed and
  // opened again. The project's other folders are watched the same way.
  const workingDirs = useMemo(
    () => (workingDir ? [workingDir] : []),
    [workingDir],
  )
  const folderTick = useFolderChanges(workingDirs, active && shellAvailable)
  // biome-ignore lint/correctness/useExhaustiveDependencies: status, focusTick and folderTick are re-read tokens, not inputs
  useEffect(() => {
    if (!active || !workingDir || !shellAvailable) return
    let alive = true
    void (async () => {
      const client = await getIiiClient()
      const summary = await readGitSummary(
        client.call.bind(client),
        workingDir,
      ).catch(() => null)
      if (alive) setGit({ dir: workingDir, summary })
    })()
    return () => {
      alive = false
    }
  }, [
    active,
    workingDir,
    shellAvailable,
    conversation.status,
    focusTick,
    folderTick,
  ])
  const summary = git?.dir === workingDir ? git.summary : null
  const gitLoading = Boolean(
    workingDir && shellAvailable && git?.dir !== workingDir,
  )

  // The other folders this chat works in: its project's, beside the
  // working folder. Each is read like the working folder, on the same
  // re-read tokens, so Changes can list every repository the agent touches.
  const inProject = Boolean(
    conversation.projectId && conversation.projectId !== NO_PROJECT,
  )
  // Read only for a chat in a project, while the panel is in sight.
  const chatProjects = useChatProjects(shellAvailable && active && inProject)
  const projectFolders = useMemo(() => {
    const id = conversation.projectId
    if (!id || id === NO_PROJECT) return [] as string[]
    return (
      chatProjects.projects.find((project) => project.id === id)?.folders ?? []
    )
  }, [chatProjects.projects, conversation.projectId])
  const otherDirs = useMemo(
    () => [...new Set(projectFolders)].filter((dir) => dir !== workingDir),
    [projectFolders, workingDir],
  )
  const otherDirsKey = otherDirs.join('\0')
  const [otherGit, setOtherGit] = useState<Record<string, GitSummary | null>>(
    {},
  )
  const otherTick = useFolderChanges(otherDirs, active && shellAvailable)
  // biome-ignore lint/correctness/useExhaustiveDependencies: status, focusTick and otherTick are re-read tokens, not inputs
  useEffect(() => {
    if (!active || !shellAvailable || otherDirs.length === 0) return
    let alive = true
    void (async () => {
      const client = await getIiiClient()
      const read = await Promise.all(
        otherDirs.map(
          async (dir) =>
            [
              dir,
              await readGitSummary(client.call.bind(client), dir).catch(
                () => null,
              ),
            ] as const,
        ),
      )
      if (alive) setOtherGit(Object.fromEntries(read))
    })()
    return () => {
      alive = false
    }
  }, [
    active,
    shellAvailable,
    otherDirsKey,
    conversation.status,
    focusTick,
    otherTick,
  ])
  // One entry per repository with changes: two folders of one repository
  // (a project folder inside the working folder's checkout) list once.
  const changedRepos = useMemo(() => {
    const repos: { root: string; summary: GitSummary }[] = []
    const seen = new Set<string>()
    const add = (dir: string, read: GitSummary | null | undefined) => {
      if (!read || read.files.length === 0) return
      const root = read.root ?? dir
      if (seen.has(root)) return
      seen.add(root)
      repos.push({ root, summary: read })
    }
    if (workingDir) add(workingDir, summary)
    // Which checkout the working folder is a worktree of is not known yet.
    if (gitLoading) return repos
    // A chat in a worktree works beside the repository's other checkouts, not
    // in them: what is changed there, mostly in the project's folder, is
    // somebody else's.
    const main = summary?.worktreeOf ?? null
    for (const dir of otherDirs) {
      const read = otherGit[dir]
      if (main && (read?.root === main || read?.worktreeOf === main)) continue
      add(dir, read)
    }
    return repos
  }, [workingDir, summary, gitLoading, otherDirs, otherGit])
  // Alone and without its folder's name, another folder's changes would pass
  // for the chat's own.
  const nameChangedRepos =
    changedRepos.length > 1 || changedRepos.some((r) => r.summary !== summary)
  const changedFiles = changedRepos.reduce(
    (total, repo) => total + repo.summary.files.length,
    0,
  )

  // What the conversation gathered: the engine's lists when it has
  // `harness::context-items`, else the parse of the loaded transcript.
  const fromEngine = items !== null
  const parsed = useMemo(
    () =>
      fromEngine
        ? null
        : {
            ...collectChatLinks(conversation.messages),
            sources: linkSourceMessages(conversation.messages),
          },
    [fromEngine, conversation.messages],
  )
  // Read again when a turn ends, which the status tells.
  const linked = useLinkedItems(
    linkHolder(conversation, conversations),
    active,
    conversation.status,
  )
  const namedLinks = useMemo<LinkRow[]>(
    () =>
      items
        ? items.links.map((link) => ({
            url: link.url,
            host: link.host,
            title: link.title,
            entryId: link.entry_id || undefined,
            sessionId: link.session_id,
          }))
        : (parsed?.links ?? []).map((link) => ({
            url: link.url,
            host: link.host,
            messageId: parsed?.sources.get(link.url),
          })),
    [items, parsed],
  )
  // What is linked has a row of its own.
  const links = namedLinks.filter(
    ({ url }) => !linked.some((item) => isPageOf(item, url)),
  )
  // Linked first, all of them up to a limit: the others only fill up the usual few.
  const linkedPrs = useMemo(
    () => linkedPullRequests(linked).slice(0, LINKED_PR_LIMIT),
    [linked],
  )
  const mentioned = useMemo<PullRequestRef[]>(() => {
    const refs = new Map<string, PullRequestRef>()
    for (const pr of [
      ...linkedPrs,
      ...(items?.pull_requests ?? parsed?.pullRequests ?? []),
    ]) {
      const { repo, number, url } = pr
      const key = pullRequestKey(pr)
      if (!refs.has(key)) refs.set(key, { repo, number, url })
    }
    return [...refs.values()]
  }, [items, parsed, linkedPrs])
  /** Where each pull request was named, for "Show in conversation". */
  const prOrigin = (
    pr: PullRequestRef,
  ): { entryId?: string; messageId?: string } | null => {
    const key = `${pr.repo}#${pr.number}`
    const fromItems = items?.pull_requests.find(
      (item) => `${item.repo}#${item.number}` === key,
    )
    if (fromItems?.entry_id) return { entryId: fromItems.entry_id }
    const messageId = parsed?.sources.get(key)
    return messageId ? { messageId } : null
  }
  const show = onShowInConversation
  /* "Show in conversation". A row a sub-agent gathered names an entry of
     the sub-agent's conversation (`sessionId`): that conversation opens, as
     its row in Agents does, and lands on the entry. */
  const showEntry = (
    target: { entryId?: string; messageId?: string; sessionId?: string } | null,
  ): ItemMenuEntry[] => {
    if (!target) return []
    const { entryId, messageId, sessionId } = target
    if (sessionId && sessionId !== conversation.id) {
      return entryId
        ? [
            {
              label: 'Show in conversation',
              icon: menuIcons.show,
              onSelect: () => {
                // Focus first, open second: a chat placed by the open reads
                // the request on its first render (as the traces' link).
                requestChatMessageFocus({ sessionId, entryId })
                onOpenConversation(sessionId)
              },
            },
          ]
        : []
    }
    return show && (entryId || messageId)
      ? [
          {
            label: 'Show in conversation',
            icon: menuIcons.show,
            onSelect: () => show({ entryId, messageId }),
          },
        ]
      : []
  }
  const mentionedKey = mentioned.map((pr) => `${pr.repo}#${pr.number}`).join()
  const repo = summary?.repo ?? null
  const branch = summary?.branch ?? null
  const worktreeOf = summary?.worktreeOf ?? null
  // `gh` for reads and actions.
  const ghVia = useGhRunner({ githubAvailable, shellAvailable, workingDir })
  const withGh = useCallback(async () => (ghVia ? ghVia() : null), [ghVia])
  const readPullRequest = useCallback<ReadPullRequest>(
    async ({ repo, number }) => {
      const gh = await withGh()
      return gh ? ghSource(gh).view(repo, number) : null
    },
    [withGh],
  )
  const [pullRequests, setPullRequests] = useState<PullRequestRow[]>([])
  const {
    begin: beginRead,
    read: readOnePr,
    isRead,
    withRead,
  } = useReadOnOpen(withGh)
  /** The repo and branch whose PRs were read: no Create PR before that. */
  const [prsReadFor, setPrsReadFor] = useState<string | null>(null)
  const [prTick, setPrTick] = useState(0)
  const seenPrTick = useRef(0)
  /** The branch `pullRequests` was read for. */
  const readTarget = useRef<string | null>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: mentionedKey stands for `mentioned`; status and prTick re-read
  useEffect(() => {
    if (!active) return
    if (!ghVia || (!(repo && branch) && mentioned.length === 0)) {
      setPullRequests([])
      return
    }
    let alive = true
    // Something was done to a pull request: an answer from before doesn't do.
    const fresh = prTick !== seenPrTick.current
    void (async () => {
      const at = beginRead()
      const gh = await withGh()
      const read = gh
        ? await readPullRequests(sharedSource(ghSource(gh), { fresh }), {
            repo,
            branch,
            mentioned,
            linked: linkedPrs.length,
          }).catch(() => null)
        : null
      if (!alive) return
      seenPrTick.current = prTick
      const target = `${repo}@${branch}`
      const sameBranch = readTarget.current === target
      readTarget.current = target
      // Without any answer (`gh` out of reach) the rows stay as they are.
      setPullRequests((shown) => {
        if (read) return keepUnread(read, shown, sameBranch, at)
        return sameBranch ? shown.map((row) => keptRow(row, at)) : []
      })
      // Only a read that answered for the branch says it has no PR.
      setPrsReadFor(read?.branchListed ? `${repo}@${branch}` : null)
    })()
    return () => {
      alive = false
    }
  }, [
    active,
    ghVia,
    withGh,
    workingDir,
    repo,
    branch,
    mentionedKey,
    linkedPrs.length,
    conversation.status,
    prTick,
    focusTick,
  ])
  const sessionMetadata = conversation.sessionMetadata
  const dismissed = useMemo(
    () => new Set(dismissedPullRequests({ sessionMetadata })),
    [sessionMetadata],
  )
  // The engine's own reading of each PR (its state and checks come from the
  // github worker, cached 120 s): listed where this tab's gh read has no row
  // for it (no gh, or gh in the folder failed or is signed out), and its
  // checks where that read got the row but no answer for them.
  const engineRows = useMemo<PullRequestRow[]>(
    () =>
      !items
        ? []
        : items.pull_requests.map((pr) => ({
            repo: pr.repo,
            number: pr.number,
            url: pr.url,
            // No title read (no github worker): the repo, after the "#482".
            title: pr.title ?? pr.repo,
            state: pr.state ?? 'open',
            checks:
              pr.checks === 'passing'
                ? 'pass'
                : pr.checks === 'failing'
                  ? 'fail'
                  : pr.checks === 'pending'
                    ? 'pending'
                    : null,
            counts: pr.check_counts ?? null,
            additions: null,
            deletions: null,
            autoMerge: false,
            headRefName: null,
            mentioned: pr.source === 'mentioned',
          })),
    [items],
  )
  const linkedPrIds = new Set(linked.map((item) => item.id))
  /** Linking a pull request brings back one that was dismissed before. */
  const shown = (pr: PullRequestRow) =>
    linkedPrIds.has(githubPullRequestId(pr)) ||
    !dismissed.has(pullRequestKey(pr))
  const panelRef = useRef<HTMLDivElement>(null)
  const chooseRef = useRef<HTMLButtonElement>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: pullRequests re-runs it, also for a new read
  useEffect(() => {
    const at = beginRead()
    setPullRequests((shown) => overByNow(shown, engineRows, at))
  }, [engineRows, pullRequests])
  const numberedRows = useEngineRows(engineRows, beginRead)
  const readKeys = new Set(pullRequests.map(pullRequestKey))
  /** The list's last read says how these stand for a merge. */
  const freshKeys = new Set(
    pullRequests.filter((pr) => pr.merge && !pr.failedAt).map(pullRequestKey),
  )
  /** Also what was dismissed: that is out of the list, not out of the way. */
  const allPrs = [
    ...withEngineChecks(pullRequests.map(withRead), engineRows),
    ...numberedRows
      .filter((pr) => !readKeys.has(pullRequestKey(pr)))
      .map(withRead),
  ]
  const dismissedPrs = (
    onRestorePullRequest
      ? [...dismissed].filter(
          (key) => !linkedPrs.some((pr) => pullRequestKey(pr) === key),
        )
      : []
  ).map((key) => ({
    key,
    title: [...pullRequests, ...engineRows].find(
      (pr) => pullRequestKey(pr) === key,
    )?.title,
  }))
  /** Engine rows whose state nobody read (no github worker): no chip, no tint. */
  const unknownState = new Set(
    (items?.pull_requests ?? [])
      .filter(
        (pr) =>
          !pr.state && !readKeys.has(`${pr.repo}#${pr.number}`) && !isRead(pr),
      )
      .map((pr) => `${pr.repo}#${pr.number}`),
  )
  // One that is linked has the state it was last read with: nobody else having
  // read it now is no reason to show less.
  const stateLinked = new Set(
    linked.filter((item) => item.state).map((item) => item.id),
  )
  const listedPrs = allPrs.filter(
    (pr) =>
      shown(pr) &&
      !(
        unknownState.has(pullRequestKey(pr)) &&
        stateLinked.has(githubPullRequestId(pr))
      ),
  )
  useNeedsOpener(
    listedPrs.length > 0 || links.some(({ url }) => mayBeItem(url)),
  )
  // Issues, tickets, and the pull requests nobody read above.
  const listedPrIds = new Set(listedPrs.map(githubPullRequestId))
  // In the order of the read ones, so that no row jumps once it is read.
  const otherLinked = newestOpenFirst(linked).filter(
    (item) => !listedPrIds.has(item.id),
  )
  // For the checks in `linkedItemRow`.
  useChecksOfEach(otherLinked)
  const [prBusy, setPrBusy] = useState<Record<string, boolean>>({})
  const busy = (pr: PullRequestRow, on: boolean) =>
    setPrBusy((current) => ({ ...current, [pullRequestKey(pr)]: on }))
  const [prNotice, setPrNotice] = useState<{
    key: string
    text: string
    /** Where it isn't about a change of the pull request. */
    headline?: string
  } | null>(null)
  const notice = (pr: PullRequestRef, text: string, headline?: string) =>
    setPrNotice({
      key: pullRequestKey(pr),
      text: `#${pr.number}: ${text}`,
      headline,
    })
  // "Not merged yet" goes once it is.
  const prError =
    prNotice?.text.endsWith(NOT_YET) &&
    listedPrs.some((pr) => pullRequestKey(pr) === prNotice.key && isOver(pr))
      ? null
      : prNotice?.text
  const rereadPrs = () => setPrTick((tick) => tick + 1)
  /** Reads it again, after an error too: the row may be old, or it went
   * through after all. */
  const answered = (pr: PullRequestRef, error?: string | null) => {
    if (error) notice(pr, error)
    rereadPrs()
    if (!freshKeys.has(pullRequestKey(pr))) void readOnePr(pr)
  }
  const { write: writeTask, notice: taskNotice } = usePullRequestTasks({
    withGh,
    onAskAgent,
    onNewChatWith,
  })
  const actOnPr = async (pr: PullRequestRow, action: PrAction) => {
    const gh = await withGh()
    if (!gh) return
    busy(pr, true)
    setPrNotice(null)
    try {
      // It opens its question, which reads the list again after an answer.
      if (action === 'merge') {
        const problem = await askToMerge(gh, pr)
        if (problem) answered(pr, problem)
        return
      }
      const { merge } = pr
      const error =
        action === 'merge-when-ready'
          ? merge &&
            (await mergeWhenReady(gh, pr, merge, hasQueue(pr, merge.base), () =>
              forgetQueue(pr, merge.base),
            ))
          : await runPullRequestAction(gh, pr, action)
      answered(pr, error)
    } finally {
      busy(pr, false)
    }
  }
  // Auto-fix: the side panel reads the PR with gh while this chat is open
  // and tells the agent what changed (lib/auto-fix). Turning it on records
  // where it starts.
  const autoFixing = useMemo(
    () => autoFixState({ sessionMetadata }),
    [sessionMetadata],
  )
  const buttonOf = (pr: PullRequestRow) =>
    pullRequestButton(pr, {
      autoFix: pullRequestKey(pr) in autoFixing,
      onTopOf: builtOn(pr, allPrs),
    })
  // The question stays as it was asked; what the rows learn meanwhile can
  // only take the answer away.
  const {
    ask: askToMerge,
    dialog: mergeDialog,
    hasQueue,
    forgetQueue,
  } = useMergeQuestion(beginRead, answered, (asked, subject) => {
    const key = pullRequestKey(asked)
    const row = listedPrs.find((pr) => pullRequestKey(pr) === key)
    return whyNoLonger(row, subject, builtOn(asked, allPrs, subject.base))
  })
  const writePrTask = async (
    pr: PullRequestRow,
    kind: PullRequestTask,
    newChat = false,
  ) => {
    busy(pr, true)
    try {
      await writeTask(pr, kind, newChat)
    } finally {
      busy(pr, false)
    }
  }
  const setAutoFix = async (pr: PullRequestRow, on: boolean) => {
    if (!onAutoFixChange) return
    if (!on) {
      onAutoFixChange(pullRequestKey(pr), null)
      return
    }
    const gh = await withGh()
    if (!gh) return
    busy(pr, true)
    try {
      const now = await readPrActivity(gh, pr, await ghViewer(gh))
      onAutoFixChange(pullRequestKey(pr), autoFixBaseline(pr, now))
    } finally {
      busy(pr, false)
    }
  }
  // The folder's branch has work and no pull request of its own yet.
  const canCreatePr = Boolean(
    onAskAgent &&
      workingDir &&
      repo &&
      branch &&
      !isDefaultBranch(branch) &&
      summary &&
      (summary.changed > 0 || summary.ahead > 0) &&
      prsReadFor === `${repo}@${branch}` &&
      !pullRequests.some(
        (pr) => !pr.mentioned && (pr.state === 'open' || pr.state === 'draft'),
      ),
  )

  const images = useMemo<GridImage[]>(() => {
    const showIn = (target: { entryId?: string; messageId?: string }) =>
      show && (target.entryId || target.messageId)
        ? [
            {
              label: 'Show in conversation',
              icon: menuIcons.show,
              onSelect: () => show(target),
            },
          ]
        : []
    if (items) {
      // An inline picture (no stored attachment) draws from the loaded
      // transcript when its entry is in the window; otherwise its tile
      // stays a placeholder that "Show in conversation" still reaches.
      const loaded = new Map<string, Attachment[]>()
      for (const source of collectChatImageSources(conversation.messages)) {
        const entry = entryIdOfMessage(source.messageId)
        loaded.set(entry, [...(loaded.get(entry) ?? []), source.image])
      }
      const used = new Map<string, number>()
      return items.images.map((image, index) => {
        let inline: Attachment | undefined
        if (!image.attachment_id) {
          const seen = used.get(image.entry_id) ?? 0
          inline = loaded
            .get(image.entry_id)
            ?.filter((a) => !a.attachmentId)
            ?.at(seen)
          used.set(image.entry_id, seen + 1)
        }
        const share = shareEntry(
          conversation.id,
          image.attachment_id,
          `image-${index + 1}`,
        )
        return {
          key: `${image.entry_id}:${image.block_index}:${index}`,
          direction: image.direction,
          image: inline,
          attachmentId: image.attachment_id,
          mime: image.mime,
          name: `Image ${index + 1}`,
          menu: [
            ...(share ? [share] : []),
            ...showIn({ entryId: image.entry_id || undefined }),
          ],
        }
      })
    }
    return collectChatImageSources(conversation.messages).map((source) => {
      const share = shareEntry(
        conversation.id,
        source.image.attachmentId,
        source.image.name,
      )
      return {
        key: `${source.messageId}:${source.image.id}`,
        direction: source.direction,
        image: source.image,
        name: source.image.name,
        menu: [
          ...(share ? [share] : []),
          ...showIn({ messageId: source.messageId }),
        ],
      }
    })
  }, [items, conversation.messages, conversation.id, show])
  const files = useMemo(
    () =>
      fromEngine ? [] : collectChatFiles(conversation.messages, workingDir),
    [fromEngine, conversation.messages, workingDir],
  )
  const attachmentCount = items ? items.attachments.length : files.length
  /** The loaded row a locally parsed file came from. */
  const fileSource = (file: ChatFile): string | undefined =>
    conversation.messages.find((message) =>
      file.attachment
        ? message.role === 'user' &&
          (message.attachments ?? []).some((a) => a.id === file.attachment?.id)
        : message.role === 'function-call' &&
          JSON.stringify(message.input ?? '').includes(file.path),
    )?.id

  const sideChatRows = sideChats?.rows
  const related = useMemo(
    () =>
      deriveLineage({
        conversation,
        conversations,
        connectionState,
        sideChats: sideChatRows,
        engineSubagents: items?.subagents,
        turns: items?.subagent_turns,
      }),
    [conversation, conversations, connectionState, sideChatRows, items],
  )
  const serversKnown = order.some(({ id }) => id === 'servers')
  const runningServers = useRunningServers(
    inSight && serversKnown && !hiddenSections.has('servers'),
  )
  const agentNames = useMemo(
    () =>
      new Map([
        ...(items?.subagents ?? []).map(
          (item) => [item.session_id, item.display ?? item.title] as const,
        ),
        ...agentRows(related.rows).flatMap(({ threadId }) => {
          const child = related.graph.nodes.get(threadId)?.thread?.conversation
          return child
            ? [[child.id, resolveSubagentAppearance(child).name] as const]
            : []
        }),
      ]),
    [items, related],
  )
  const chatTitles = useMemo(
    () => new Map(conversations.map((chat) => [chat.id, chat.title] as const)),
    [conversations],
  )
  const servers = useMemo(
    () =>
      serversOfChat(
        runningServers,
        new Set([conversation.id, ...agentNames.keys()]),
      ),
    [runningServers, conversation.id, agentNames],
  )
  const ownServers = servers.own.length + servers.ended.length
  const limits = useChatLimits(
    conversation,
    inSight &&
      !hiddenSections.has('limits') &&
      order.some(({ id }) => id === 'limits'),
  )
  const contextSnapshot = useContextSnapshot(
    conversation,
    inSight && !hiddenSections.has('context'),
  )

  // Tickets: what the chat touched, named by the board. Read again when a
  // turn ends or a new ticket shows up in the chat.
  const touches = useMemo(
    () =>
      collectChatTickets(
        conversation.messages,
        agentRows(related.rows).flatMap(({ threadId }) => {
          const child = related.graph.nodes.get(threadId)?.thread?.conversation
          return child
            ? {
                name: resolveSubagentAppearance(child).name,
                title: child.title,
                at: child.updatedAt,
              }
            : []
        }),
      ),
    [conversation.messages, related],
  )
  const touchKey = touches
    .map((touch) => touch.ref)
    .sort()
    .join()
  const [board, setBoard] = useState<KanbanBoard | null>()
  // biome-ignore lint/correctness/useExhaustiveDependencies: touchKey and status are re-read tokens
  useEffect(() => {
    if (!active || !kanbanAvailable || !touchKey) return
    let alive = true
    void (async () => {
      const client = await getIiiClient()
      const read = await readKanbanBoard(client.call.bind(client)).catch(
        () => null,
      )
      if (alive) setBoard(read)
    })()
    return () => {
      alive = false
    }
  }, [active, kanbanAvailable, touchKey, conversation.status])
  const tickets = useMemo(
    () => (board && kanbanAvailable ? ticketRows(touches, board) : []),
    [board, kanbanAvailable, touches],
  )
  // Only a kanban call is sure to be a ticket: a bare key may be UTF-8.
  const ticketsLoading =
    kanbanAvailable &&
    board === undefined &&
    touches.some((touch) => touch.action)

  const liveObservers = useMemo(
    () => observers.filter((observer) => !observer.fired),
    [observers],
  )
  // One row per observer, not per event: a standing observer checks many
  // times, and each check is a transcript event. Ended observers stay while
  // this chat holds their events, so the transcript's roll-up has a row here.
  const observerListing = useMemo(() => {
    const eventsOf = new Map<string, SystemMessage[]>()
    const latest = new Map<string, NonNullable<SystemMessage['observer']>>()
    for (const event of observerEvents) {
      const fired = event.observer
      if (!fired) continue
      const list = eventsOf.get(fired.observer_id) ?? []
      list.push(event)
      eventsOf.set(fired.observer_id, list)
      latest.set(fired.observer_id, fired)
    }
    const live = new Set(liveObservers.map((observer) => observer.id))
    // Ended when something says so: the loaded list leaves it out, or a
    // retirement record. Absent from a list still loading (or that failed)
    // says nothing, and such a row must not claim it ended.
    const ended = new Set<string>()
    const others = [...latest]
      .filter(([id]) => !live.has(id))
      .map(([id, fired]) => {
        const listed = observers.find((observer) => observer.id === id)
        if (observersListed || listed?.fired || fired.retired) ended.add(id)
        return listed ?? firedGhostRow(fired)
      })
    return { rows: [...liveObservers, ...others], eventsOf, ended, live }
  }, [observerEvents, liveObservers, observers, observersListed])
  const watches = useWatches(observerListing.rows, {
    sessionId: conversation.id,
    live: observerListing.live,
    active: active && connectionState === 'connected',
    reread: `${observerEvents.filter((event) => isWatchEvent(event.observer?.function_id)).length} ${conversation.status} ${focusTick}`,
  })
  useLiveChecks({
    rows: pullRequests.filter(shown),
    // After a lost connection they are observed anew, and so read once.
    watched:
      connectionState === 'connected'
        ? watchedPullRequests(watches.byRow.values())
        : undefined,
    since: `${repo}@${branch} ${conversation.status} ${focusTick}`,
    read:
      active && ghVia
        ? async (pr) => {
            const gh = await withGh()
            return gh && sharedSource(ghSource(gh)).checks(pr.repo, pr.number)
          }
        : null,
    onCounts: (counts) => setPullRequests((rows) => withCounts(rows, counts)),
    onSettled: () => setPrTick((tick) => tick + 1),
    shown: () =>
      panelRef.current?.querySelector<HTMLElement>(
        '[data-reorder-item="prs"]',
      ) ?? null,
  })
  const { pullRequestWatch: canWatch } = useKnownChatCapabilities()
  const stopWatching = async (pr: PullRequestRow, watch: ChatWatch) => {
    setPrNotice(null)
    await watches.turnOff(watch).catch((error: unknown) => {
      const text = errText(error)
      const headline = text.startsWith(WATCH_IS_OFF)
        ? 'No longer watching'
        : text.startsWith(WATCH_UNSURE)
          ? 'Not sure it stopped'
          : 'Still watching'
      notice(pr, text, headline)
    })
  }
  const [openObserverId, setOpenObserverId] = useState<string | null>(null)
  const [busyObserverId, setBusyObserverId] = useState<string | null>(null)
  const [confirmObserver, setConfirmObserver] =
    useState<SessionObserverInfo | null>(null)
  const dispose = async (id: string) => {
    setBusyObserverId(id)
    try {
      await onDisposeObserver(id)
      setOpenObserverId((current) => (current === id ? null : current))
    } finally {
      setBusyObserverId(null)
    }
  }
  const openObserver =
    observerListing.rows.find((observer) => observer.id === openObserverId) ??
    null

  const ticketRowsShown = capRows(tickets, SECTION_CAP, !!expanded.tickets)
  const checklistRows = capRows(
    finishedChecklists,
    CHECKLIST_CAP,
    !!expanded.checklists,
  )
  const prRows = capRows(listedPrs, SECTION_CAP, !!expanded.prs)
  // A worker's section may show some kinds of observer in its own list. Only
  // while it is drawn and says so do they leave this one: hidden, crashed or
  // with its worker away, they are back here.
  const [drawingObservers, setDrawingObservers] = useState<ReadonlySet<string>>(
    () => new Set(),
  )
  const onDrawsObservers = useCallback((id: string, draws: boolean) => {
    setDrawingObservers((current) => {
      if (current.has(id) === draws) return current
      const next = new Set(current)
      if (draws) next.add(id)
      else next.delete(id)
      return next
    })
  }, [])
  const workerSections = useExtContextSections()
  const drawnElsewhere = new Set(
    workerSections.flatMap((section) =>
      drawingObservers.has(section.id) ? (section.observes ?? []) : [],
    ),
  )
  const ownObservers = watches.rows.filter(
    (observer) => !drawnElsewhere.has(observer.functionId),
  )
  const observersFor = (functionIds: readonly string[]) =>
    observerListing.rows
      .filter((observer) => functionIds.includes(observer.functionId))
      .map(
        (observer): ContextSectionObserver => ({
          id: observer.id,
          functionId: observer.functionId,
          label: observerDisplayName(observer),
          args: observer.args,
          ended: observerListing.ended.has(observer.id),
          removable: observerListing.live.has(observer.id),
          events: observerListing.eventsOf.get(observer.id)?.length ?? 0,
        }),
      )
  const observerRows = capRows(ownObservers, SECTION_CAP, !!expanded.observers)
  const linkedRows = capRows(otherLinked, SECTION_CAP, !!expanded.linked)
  // Links can be written once the chat is on the server.
  const canLink = useKnownChatCapabilities().links && !conversation.draft
  // The newest one: it adds to what was dismissed when it is called.
  const dismiss = useRef(onDismissPullRequest)
  useEffect(() => {
    dismiss.current = onDismissPullRequest
  }, [onDismissPullRequest])
  /** Take an item off; a pull request also where the conversation names it. */
  const unlink = async (id: string, pr: PullRequestRef | null) => {
    setPrNotice(null)
    try {
      await unlinkItem(conversation.id, id)
      if (pr) dismiss.current?.(pullRequestKey(pr))
    } catch (error) {
      setPrNotice({ key: id, text: linkErrorText(error) })
    }
  }
  const linkRows = capRows(links, SECTION_CAP, !!expanded.links)
  const imageRows = capRows(images, IMAGE_CAP, !!expanded.images)
  const fileRows = capRows(files, SECTION_CAP, !!expanded.files)
  const attachmentRows = capRows(
    items?.attachments ?? [],
    SECTION_CAP,
    !!expanded.files,
  )
  const ticketsWorked = tickets.filter((row) => row.action || row.by).length
  const failingPrs = listedPrs.filter(
    (pr) => pr.checks === 'fail' && !checksUnavailable(pr),
  ).length
  const runningPrs = listedPrs.filter(
    (pr) => pr.checks === 'pending' && !pr.checksOld && !checksUnavailable(pr),
  )

  const tracking = useContextTracking({
    sessionId: conversation.id,
    workingDir,
    status: conversation.status,
    active,
    connectionState,
  })
  const [emptyWorkerSections, setWorkerSectionEmpty] = useIdSet()
  const showsRow = (id: ProjectItemId) => !hiddenSections.has(id)
  const emptyRows: Record<ProjectItemId, boolean> = {
    'project:folder': !workingDir,
    'project:branch': !branch && !gitLoading && !folder?.controls,
    'project:changes': !summary?.changed && !gitLoading,
    'project:create-pr': !canCreatePr,
  }
  // Without a folder, only its row has something to say.
  const showsProject = PROJECT_ITEMS.some(
    ({ id }) => showsRow(id) && (!emptyRows[id] || id === 'project:folder'),
  )
  const { announcement, announce } = useLiveAnnouncer()
  const onMove = (id: string, target: ReorderTarget) => {
    moveSection(
      order.map((section) => section.id),
      id,
      target,
    )
    const name = (key: string) =>
      order.find((section) => section.id === key)?.label ?? key
    announce(
      'before' in target
        ? `${name(id)}, now above ${name(target.before)}`
        : `${name(id)}, now below ${name(target.after)}`,
    )
  }

  // Each section by id, null while it has nothing to show. The order
  // kept in this browser places them; hidden ones are left out.
  const groups: Record<string, ReactNode> = {
    checklists:
      finishedChecklists.length > 0 ? (
        <Section
          id="checklists"
          label="Checklists"
          count={finishedChecklists.length}
          brief={
            <span className="truncate text-ink">
              {checklistTitle(finishedChecklists[0] as FinishedChecklist)}
            </span>
          }
        >
          {checklistRows.shown.map((list, index) => {
            const open = listOpen[list.finishedAt] ?? index === 0
            return (
              <div
                key={list.finishedAt}
                className={cn(open && 'rounded-sm bg-surface pb-1')}
              >
                <Row
                  icon={<CircleCheck aria-hidden className="text-ok" />}
                  label={checklistTitle(list)}
                  description={
                    <LiveText
                      read={() =>
                        `${list.items.length} ${list.items.length === 1 ? 'step' : 'steps'} · ${agoText(list.finishedAt)}`
                      }
                    />
                  }
                  aria-expanded={open}
                  onActivate={() =>
                    setListOpen((current) => ({
                      ...current,
                      [list.finishedAt]: !open,
                    }))
                  }
                  meta={
                    <ChevronDown
                      aria-hidden
                      className={cn(
                        'size-4 motion-safe:transition-transform',
                        !open && '-rotate-90',
                      )}
                    />
                  }
                />
                {open ? (
                  <div className="pl-5">
                    <ChecklistGroups
                      groups={checklistProgress(list).groups}
                      running={false}
                      allDetails
                    />
                  </div>
                ) : null}
              </div>
            )
          })}
          <ShowMore
            hidden={checklistRows.hidden}
            expanded={!!expanded.checklists}
            total={finishedChecklists.length}
            cap={CHECKLIST_CAP}
            onToggle={() => toggle('checklists')}
          />
        </Section>
      ) : null,
    tracking: (
      <Section
        id="tracking"
        label="Tracking"
        count={tracking.items.length}
        brief={
          <span className="truncate text-ink-faint">
            {tracking.items[0]
              ? `${tracking.items[0].title}${tracking.items[0].progress !== null ? ` · ${tracking.items[0].progress}%` : ''}`
              : 'Ask in chat to add tracking'}
          </span>
        }
      >
        <ContextTrackingBody {...tracking} onAskAgent={onAskAgent} />
      </Section>
    ),
    project: showsProject ? (
      <Section
        id="project"
        label="Project"
        brief={
          workingDir ? (
            <span className="truncate font-mono text-ink-ghost">
              {(showsRow('project:branch') && branch) || basename(workingDir)}
              {showsRow('project:changes') && summary && summary.changed > 0
                ? ` · ${summary.changed} changed`
                : ''}
            </span>
          ) : null
        }
        // A worker's control that is making a worktree still moves the chat
        // there after this is folded.
        keepMounted={Boolean(folder?.controls)}
        // Nor does a phone's filter drop it.
        hidden={filter !== 'all'}
      >
        <BranchAsk
          anchor={folderRowRef}
          asked={active && !projectFolded && branchAsked}
          onTaken={() => onBranchAsked?.(false)}
        />
        {workingDir ? (
          <>
            <div ref={folderRowRef} className="flex min-w-0 flex-col">
              {showsRow('project:folder') ? (
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>
                    <Row
                      icon={<FolderGlyph />}
                      label={basename(workingDir)}
                      suffix={parentDir(workingDir)}
                      suffixIsPath
                      title={workingDir}
                      description={
                        worktreeOf ? <WorktreeOf checkout={worktreeOf} /> : null
                      }
                      ariaLabel={`Folder ${workingDir}${worktreeOf ? `, worktree of ${worktreeOf}` : ''}`}
                      meta={<ChevronDown aria-hidden className="size-4" />}
                    />
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="start">
                    {onNewChatHere ? (
                      <DropdownMenuItem onSelect={onNewChatHere}>
                        <Plus aria-hidden className="size-4 text-ink-faint" />
                        New chat in this folder
                      </DropdownMenuItem>
                    ) : null}
                    <DropdownMenuItem
                      onSelect={() =>
                        requestPanelOpen({
                          pageId: 'ide',
                          context: {
                            type: 'agent-terminal',
                            cwd: workingDir,
                            command: '',
                          },
                        })
                      }
                    >
                      <SquareTerminal
                        aria-hidden
                        className="size-4 text-ink-faint"
                      />
                      Open in terminal
                    </DropdownMenuItem>
                    <EditorMenuItems
                      target={{ path: workingDir, kind: 'folder' }}
                      shortcut
                    />
                    <DropdownMenuItem
                      onSelect={() => void copyTextToClipboard(workingDir)}
                    >
                      <Copy aria-hidden className="size-4 text-ink-faint" />
                      Copy path
                    </DropdownMenuItem>
                    {repo ? (
                      <>
                        <DropdownMenuSeparator />
                        <DropdownMenuItem
                          onSelect={() =>
                            openLink(`https://github.com/${repo}`)
                          }
                        >
                          <ExternalLink
                            aria-hidden
                            className="size-4 text-ink-faint"
                          />
                          Open repository on GitHub
                        </DropdownMenuItem>
                      </>
                    ) : null}
                  </DropdownMenuContent>
                </DropdownMenu>
              ) : null}
            </div>
            {gitLoading &&
            (showsRow('project:branch') || showsRow('project:changes')) ? (
              <div className="flex flex-col gap-2 px-3 py-1.5" aria-hidden>
                <Skeleton className="h-3 w-40" />
                <Skeleton className="h-3 w-28" />
              </div>
            ) : null}
            {branch && showsRow('project:branch') ? (
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Row
                    icon={<GitBranch aria-hidden />}
                    label={branch}
                    mono
                    ariaLabel={`Branch ${branch}`}
                    meta={
                      <>
                        {summary && summary.ahead > 0 ? (
                          <span className={uiClasses.treeItemMeta}>
                            {summary.ahead} ahead
                          </span>
                        ) : null}
                        <ChevronDown aria-hidden className="size-4" />
                      </>
                    }
                  />
                </DropdownMenuTrigger>
                <DropdownMenuContent align="start">
                  <DropdownMenuItem
                    onSelect={() => void copyTextToClipboard(branch)}
                  >
                    <Copy aria-hidden className="size-4 text-ink-faint" />
                    Copy branch name
                  </DropdownMenuItem>
                  {repo ? (
                    <DropdownMenuItem
                      onSelect={() =>
                        openLink(
                          `https://github.com/${repo}/tree/${encodeURIComponent(branch)}`,
                        )
                      }
                    >
                      <ExternalLink
                        aria-hidden
                        className="size-4 text-ink-faint"
                      />
                      Open branch on GitHub
                    </DropdownMenuItem>
                  ) : null}
                </DropdownMenuContent>
              </DropdownMenu>
            ) : null}
            {folder?.controls && showsRow('project:branch') ? (
              <div
                data-project-controls=""
                className="flex min-w-0 flex-wrap items-center gap-1 px-2"
              >
                {folder.controls}
              </div>
            ) : null}
            {summary && summary.changed > 0 && showsRow('project:changes') ? (
              <Row
                icon={<FileDiff aria-hidden />}
                label={`${summary.changed} changed ${summary.changed === 1 ? 'file' : 'files'}`}
                title="Open the changes in the IDE"
                onActivate={() => openSourceControl(workingDir)}
                meta={
                  <>
                    {summary.added > 0 ? (
                      <span
                        className={cn(deltaClassName, 'text-diff-addition')}
                      >
                        +{summary.added}
                      </span>
                    ) : null}
                    {summary.removed > 0 ? (
                      <span
                        className={cn(deltaClassName, 'text-diff-deletion')}
                      >
                        −{summary.removed}
                      </span>
                    ) : null}
                    <ChevronRight aria-hidden className="size-4" />
                  </>
                }
              />
            ) : null}
            {canCreatePr &&
            showsRow('project:create-pr') &&
            workingDir &&
            repo &&
            branch ? (
              <Row
                icon={<GitPullRequestCreate aria-hidden />}
                label="Create pull request"
                title="Ask the agent to commit, push and open a pull request"
                onActivate={() =>
                  onAskAgent?.(
                    createPullRequestPrompt({
                      folder: workingDir,
                      branch,
                      repo,
                    }),
                    false,
                  )
                }
                meta={
                  <span className={uiClasses.treeItemMeta}>draft in chat</span>
                }
              />
            ) : null}
          </>
        ) : (
          <div ref={folderRowRef}>
            <EmptyState
              compact
              icon={FolderOpen}
              title="No folder"
              description={
                folder?.picker
                  ? 'Once chosen, the chat keeps it.'
                  : 'This chat works without one.'
              }
            />
            {folder?.picker ? (
              <DirectoryPicker
                {...folder.picker}
                triggerAppearance="chip"
                emptyLabel="Choose a folder"
                popoverAlign="start"
                className="px-2 pb-1"
              />
            ) : null}
          </div>
        )}
      </Section>
    ) : null,
    changes:
      changedFiles > 0 ? (
        <Section
          id="changes"
          label="Changes"
          count={changedFiles}
          brief={
            <span className="truncate text-ink-faint">
              {changedRepos.length > 1
                ? `${changedFiles} files in ${changedRepos.length} repositories`
                : `${changedFiles} ${changedFiles === 1 ? 'file' : 'files'}`}
            </span>
          }
        >
          {changedRepos.map(({ root, summary: repoSummary }) => {
            const key = `changes:${root}`
            const rows = capRows(
              repoSummary.files,
              SECTION_CAP,
              !!expanded[key],
            )
            return (
              <div key={root} className="flex flex-col">
                {/* Several repositories, or another than the chat's: each
 under its own folder row, which opens its Source control. */}
                {nameChangedRepos ? (
                  <Row
                    icon={<FolderGlyph />}
                    label={basename(root)}
                    suffix={repoSummary.branch ?? undefined}
                    title={root}
                    ariaLabel={`${basename(root)}, ${repoSummary.files.length} changed`}
                    onActivate={() => openSourceControl(root)}
                    meta={
                      <span className={uiClasses.treeItemMeta}>
                        {repoSummary.files.length}
                      </span>
                    }
                  />
                ) : null}
                {rows.shown.map((file) => (
                  <ChangeRow key={file.path} file={file} root={root} />
                ))}
                <ShowMore
                  hidden={rows.hidden}
                  expanded={!!expanded[key]}
                  total={repoSummary.files.length}
                  cap={SECTION_CAP}
                  onToggle={() => toggle(key)}
                />
              </div>
            )
          })}
        </Section>
      ) : null,
    tickets: ticketsLoading ? (
      <Section id="tickets" label="Tickets">
        <div className="flex flex-col gap-2 px-3 py-1.5" aria-hidden>
          <Skeleton className="h-3 w-44" />
          <Skeleton className="h-3 w-28" />
        </div>
      </Section>
    ) : tickets.length > 0 ? (
      <Section
        id="tickets"
        label="Tickets"
        count={tickets.length}
        brief={plural([
          [ticketsWorked, 'worked here', 'worked here'],
          [tickets.length - ticketsWorked, 'mentioned', 'mentioned'],
        ])}
      >
        {ticketRowsShown.shown.map((row) => (
          <TicketItem key={row.ticket.key} row={row} />
        ))}
        <ShowMore
          hidden={ticketRowsShown.hidden}
          expanded={!!expanded.tickets}
          total={tickets.length}
          cap={SECTION_CAP}
          onToggle={() => toggle('tickets')}
        />
      </Section>
    ) : null,
    prs:
      listedPrs.length + dismissedPrs.length + otherLinked.length > 0 ||
      canLink ? (
        <Section
          id="prs"
          label="Pull requests and issues"
          count={listedPrs.length + otherLinked.length || undefined}
          action={
            canLink ? (
              <LinkItemButton
                sessionId={conversation.id}
                repo={repo}
                readPullRequest={ghVia ? readPullRequest : undefined}
              />
            ) : undefined
          }
          brief={
            failingPrs > 0 ? (
              <>
                <StatusDot tone="alert" />
                <span className="text-ink">{failingPrs} failing</span>
              </>
            ) : runningPrs.length > 0 ? (
              <>
                <StatusDot tone="accent" pulse />
                <span className="text-ink">
                  {runningPrs.length === 1
                    ? checksText(runningPrs[0])
                    : `${runningPrs.length} pull requests running`}
                </span>
              </>
            ) : null
          }
        >
          {prRows.shown.map((pr) => {
            const stateRead = !unknownState.has(pullRequestKey(pr))
            const next = buttonOf(pr)
            const watch = watchOf(
              pr,
              watches.byRow.values(),
              observerListing.live,
            )
            const task =
              next?.kind === 'fix' || next?.kind === 'resolve'
                ? next.kind
                : null
            return (
              <WebRow
                key={`${pr.repo}#${pr.number}`}
                icon={<GitPullRequest aria-hidden />}
                color={stateRead ? PR_STATE_COLOR[pr.state] : undefined}
                label={
                  <>
                    <span className="mr-1.5 font-mono text-xs text-ink-faint">
                      #{pr.number}
                    </span>
                    {pr.title}
                  </>
                }
                title={pr.url}
                ariaLabel={[
                  `#${pr.number} ${pr.title}`,
                  stateRead && PR_STATE_LABEL[pr.state],
                  checksText(pr)?.replace(/^(?!checks )/i, 'checks: '),
                  pr.autoMerge && ARMED,
                ]
                  .filter(Boolean)
                  .join(', ')}
                url={pr.url}
                description={
                  stateRead ? (
                    <PullRequestFacts
                      pr={pr}
                      linked={linkedPrIds.has(githubPullRequestId(pr))}
                    />
                  ) : (
                    // Without the github worker the engine reads no state
                    // or title (spec §1.2.4): where the PR came from.
                    <span className="truncate">
                      {linkedPrIds.has(githubPullRequestId(pr))
                        ? 'Linked to this chat'
                        : pr.mentioned
                          ? 'Mentioned in the conversation'
                          : 'Created here'}
                    </span>
                  )
                }
                button={
                  <>
                    {watch ? (
                      <PullRequestEye
                        number={pr.number}
                        onStop={() => stopWatching(pr, watch)}
                      />
                    ) : null}
                    {next && (!task || onAskAgent) ? (
                      <PullRequestButton
                        state={next}
                        number={pr.number}
                        busy={!!prBusy[pullRequestKey(pr)]}
                        onAct={(kind) =>
                          void (kind === 'fix' || kind === 'resolve'
                            ? writePrTask(pr, kind)
                            : actOnPr(pr, kind))
                        }
                      />
                    ) : null}
                  </>
                }
                // The line below says it too: there is no room beside a
                // button, or for what the line says once it merges by itself.
                meta={
                  stateRead && !next && !pr.autoMerge ? (
                    <span
                      data-pr-state={pr.state}
                      className="rounded-sm bg-surface px-1.5 text-meta leading-4 text-ink-faint"
                    >
                      {PR_STATE_LABEL[pr.state]}
                    </span>
                  ) : null
                }
                actions={
                  <PullRequestMenu
                    pr={pr}
                    onShow={
                      show && prOrigin(pr)
                        ? () => {
                            const origin = prOrigin(pr)
                            if (origin) show(origin)
                          }
                        : undefined
                    }
                    onWatch={
                      canWatch && onAskAgent && !watch
                        ? () => void writePrTask(pr, 'watch')
                        : undefined
                    }
                    busy={!!prBusy[pullRequestKey(pr)]}
                    newChatTask={
                      // `summary`: the folder is in a git repository.
                      task && onNewChatWith && summary
                        ? {
                            label:
                              task === 'fix'
                                ? 'Fix in a new chat'
                                : 'Resolve in a new chat',
                            onSelect: () => void writePrTask(pr, task, true),
                          }
                        : undefined
                    }
                    canMerge={next?.kind === 'merge' && !next.blocked}
                    onTopOf={builtOn(pr, allPrs)}
                    queues={hasQueue(pr, pr.merge?.base)}
                    canWrite={ghVia !== null}
                    onOpen={() => {
                      if (
                        ghVia &&
                        (pr.isOld || !freshKeys.has(pullRequestKey(pr)))
                      )
                        void readOnePr(pr)
                    }}
                    autoFix={pullRequestKey(pr) in autoFixing}
                    autoFixAvailable={
                      ghVia !== null && Boolean(onAutoFixChange && onAskAgent)
                    }
                    onViewChanges={() =>
                      workingDir && pr.headRefName === branch
                        ? openSourceControl(workingDir)
                        : openLink(`${pr.url}/files`)
                    }
                    onAction={(action) => void actOnPr(pr, action)}
                    onAutoFix={(on) => void setAutoFix(pr, on)}
                    linked={linkedPrIds.has(githubPullRequestId(pr))}
                    onDismiss={
                      linkedPrIds.has(githubPullRequestId(pr))
                        ? canLink
                          ? () => void unlink(githubPullRequestId(pr), pr)
                          : undefined
                        : onDismissPullRequest
                          ? () => onDismissPullRequest(pullRequestKey(pr))
                          : undefined
                    }
                  />
                }
              />
            )
          })}
          <ShowMore
            hidden={prRows.hidden}
            expanded={!!expanded.prs}
            total={listedPrs.length}
            cap={SECTION_CAP}
            onToggle={() => toggle('prs')}
          />
          {linkedRows.shown.map((item) => {
            const { url } = item
            const open = url ? () => openLink(url) : undefined
            const pr = githubPullRequest(item)
            const named = namedLinks.filter((link) => isPageOf(item, link.url))
            // A link to one of its comments has a text about the comment.
            const own = named.find(
              (link) =>
                link.title && link.url.toLowerCase() === url?.toLowerCase(),
            )
            return (
              <Row
                key={item.id}
                {...linkedItemRow(item, own?.title)}
                onActivate={open}
                actions={
                  <LinkedItemMenu
                    item={item}
                    entries={showEntry(named[0] ?? (pr && prOrigin(pr)))}
                    onOpen={open}
                    onUnlink={
                      canLink ? () => void unlink(item.id, pr) : undefined
                    }
                  />
                }
              />
            )
          })}
          <ShowMore
            hidden={linkedRows.hidden}
            expanded={!!expanded.linked}
            total={otherLinked.length}
            cap={SECTION_CAP}
            onToggle={() => toggle('linked')}
          />
          {listedPrs.length + otherLinked.length === 0 ? (
            <p className="px-2 py-1.5 font-inter text-xs text-ink-faint">
              Nothing linked yet.
            </p>
          ) : null}
          <DismissedPullRequests
            dismissed={dismissedPrs}
            onRestore={onRestorePullRequest}
          />
          {prError ? (
            <StatusPanel
              variant="alert"
              role="alert"
              className="mx-2 mt-1"
              headline={
                prNotice?.headline ??
                (prError.endsWith(NO_ANSWER)
                  ? 'No answer from GitHub'
                  : prError.endsWith(NOT_YET)
                    ? 'Not merged yet'
                    : 'Pull request not changed')
              }
              detail={prError}
              action={
                <Button variant="secondary" onClick={() => setPrNotice(null)}>
                  Dismiss
                </Button>
              }
            />
          ) : null}
        </Section>
      ) : null,
    images:
      images.length > 0 ? (
        <Section
          id="images"
          label="Images"
          count={images.length}
          extra={
            <span className="flex items-center gap-1 text-meta font-normal text-ink-faint">
              <span aria-hidden>· ↑</span> Sent <span aria-hidden>· ↓</span>{' '}
              Received
            </span>
          }
        >
          <ImageGrid
            images={imageRows.shown}
            sessionId={conversation.id}
            hidden={imageRows.hidden}
            onShowMore={() => toggle('images')}
          />
          {/* The "+N" tile unfolds the pictures; this folds them back. */}
          {expanded.images ? (
            <ShowMore
              hidden={0}
              expanded
              total={images.length}
              cap={IMAGE_CAP}
              onToggle={() => toggle('images')}
            />
          ) : null}
        </Section>
      ) : null,
    attachments:
      attachmentCount > 0 ? (
        <Section id="attachments" label="Attachments" count={attachmentCount}>
          {items
            ? attachmentRows.shown.map((item) => {
                const Icon = fileIconFor(item.name, item.mime)
                const size = attachmentSize(item.size)
                const share = shareEntry(
                  conversation.id,
                  item.attachment_id,
                  item.name,
                )
                const open = item.attachment_id
                  ? () =>
                      void downloadStoredAttachment(
                        conversation.id,
                        item.attachment_id as string,
                        item.name,
                      ).catch(() => {})
                  : item.path
                    ? () => openChatFile({ path: item.path as string }, null)
                    : undefined
                return (
                  <Row
                    key={`${item.entry_id}:${item.attachment_id ?? item.path ?? item.name}`}
                    icon={<Icon aria-hidden />}
                    label={item.name}
                    title={item.path ?? item.name}
                    ariaLabel={`Open ${item.name}`}
                    onActivate={open}
                    meta={
                      size ? (
                        <span
                          className={cn(uiClasses.treeItemMeta, 'font-mono')}
                        >
                          {size}
                        </span>
                      ) : null
                    }
                    actions={
                      <ItemMenu
                        label={`Actions for ${item.name}`}
                        entries={[
                          ...(open
                            ? [
                                {
                                  label: 'Open',
                                  icon: menuIcons.open,
                                  onSelect: open,
                                },
                              ]
                            : []),
                          ...(share ? [share] : []),
                          ...showEntry({
                            entryId: item.entry_id || undefined,
                          }),
                        ]}
                      />
                    }
                  />
                )
              })
            : fileRows.shown.map((file) => (
                <FileRow
                  key={file.attachment ? file.attachment.id : file.path}
                  file={file}
                  sessionId={conversation.id}
                  menu={showEntry({ messageId: fileSource(file) })}
                />
              ))}
          <ShowMore
            hidden={items ? attachmentRows.hidden : fileRows.hidden}
            expanded={!!expanded.files}
            total={attachmentCount}
            cap={SECTION_CAP}
            onToggle={() => toggle('files')}
          />
        </Section>
      ) : null,
    subagents:
      related.rows.length > 0 || sideChats ? (
        <Section
          id="subagents"
          label="Related chats"
          count={related.total || undefined}
          extra={
            related.running > 0 ? (
              <span className="flex shrink-0 items-center gap-1.5 text-meta font-normal whitespace-nowrap text-ink">
                <StatusDot tone="accent" pulse />
                {related.running} running
              </span>
            ) : null
          }
          action={
            sideChats ? (
              <Button
                variant="quiet"
                size="sm"
                aria-label="New side chat"
                data-side-chat-new=""
                disabled={sideChats.opening}
                onClick={sideChats.onNew}
              >
                <Plus aria-hidden className="size-4" />
                New
              </Button>
            ) : null
          }
        >
          <ThreadRelationshipsPanel
            lineage={related}
            onOpenConversation={onOpenConversation}
            sideChats={sideChats}
            showEntries={({ conversation: child }) =>
              showEntry({
                messageId: conversation.messages.find(
                  (message) =>
                    message.role === 'function-call' &&
                    child?.parentFunctionCallId !== undefined &&
                    message.functionCallId === child.parentFunctionCallId,
                )?.id,
              })
            }
          />
        </Section>
      ) : null,
    observers:
      ownObservers.length > 0 ? (
        <Section
          id="observers"
          label="Observers"
          count={ownObservers.length}
          brief={
            <span className="truncate font-mono text-ink-ghost">
              {[...new Set(ownObservers.map((t) => t.functionId))].join(' · ')}
            </span>
          }
        >
          {observerRows.shown.map((observer) => {
            const watch = watches.byRow.get(observer.id)
            if (watch)
              return (
                <WatchRow
                  key={watch.key}
                  watch={watch}
                  open={openObserverId === observer.id}
                  onOpen={() => setOpenObserverId(observer.id)}
                  onTurnOff={watches.turnOff}
                />
              )
            const label = observerDisplayName(observer)
            const ended = observerListing.ended.has(observer.id)
            const removable = observerListing.live.has(observer.id)
            const events =
              observerListing.eventsOf.get(observer.id)?.length ?? 0
            // The count first: it is what the transcript's roll-up counted,
            // and a long trigger truncates after it, not over it.
            const summary = [
              events > 0
                ? `${events} ${events === 1 ? 'event' : 'events'}`
                : null,
              observerTrigger(observer),
            ]
              .filter(Boolean)
              .join(' · ')
            return (
              <Row
                key={observer.id}
                data-observer-row={ended ? 'ended' : 'live'}
                icon={
                  // The icon slot paints ended rows in the ghost ink; a live
                  // observer is the warning colour.
                  <span className={cn('flex', !ended && 'text-warn')}>
                    <ObserverIcon size={16} aria-hidden />
                  </span>
                }
                label={label}
                mono={label === observer.functionId}
                description={
                  <span className="truncate text-xs text-ink-faint">
                    {summary}
                  </span>
                }
                onActivate={() => setOpenObserverId(observer.id)}
                aria-current={
                  openObserverId === observer.id ? 'true' : undefined
                }
                ariaLabel={`Show ${label}`}
                meta={<ObserverStatus ended={ended} />}
                actions={
                  !removable ? undefined : (
                    <Tooltip>
                      <TooltipTrigger
                        render={
                          <TreeItemAction
                            data-tone="alert"
                            aria-label={`Remove ${label}`}
                            disabled={busyObserverId === observer.id}
                            onClick={(event) => {
                              event.stopPropagation()
                              setConfirmObserver(observer)
                            }}
                          >
                            <X aria-hidden />
                          </TreeItemAction>
                        }
                      />
                      <TooltipContent side="bottom">Remove</TooltipContent>
                    </Tooltip>
                  )
                }
              />
            )
          })}
          <ShowMore
            hidden={observerRows.hidden}
            expanded={!!expanded.observers}
            total={ownObservers.length}
            cap={SECTION_CAP}
            onToggle={() => toggle('observers')}
          />
        </Section>
      ) : null,
    links:
      links.length > 0 ? (
        <Section
          id="links"
          label="Links"
          count={links.length}
          brief={
            <span className="truncate font-mono text-ink-ghost">
              {[...new Set(links.map((link) => link.host))]
                .slice(0, 2)
                .join(' · ')}
            </span>
          }
        >
          {linkRows.shown.map((link) => (
            <WebRow
              key={link.url}
              icon={<Globe aria-hidden />}
              label={link.title ?? link.host}
              title={link.url}
              url={link.url}
              description={
                <span className="truncate font-mono text-ink-ghost">
                  {link.url}
                </span>
              }
              actions={
                <ItemMenu
                  label={`Actions for ${link.url}`}
                  entries={[
                    {
                      label: mayBeItem(link.url) ? 'Open the website' : 'Open',
                      icon: menuIcons.open,
                      onSelect: () => openLink(link.url),
                    },
                    copyLinkEntry(link.url),
                    ...showEntry({
                      entryId: link.entryId,
                      messageId: link.messageId,
                      sessionId: link.sessionId,
                    }),
                  ]}
                />
              }
            />
          ))}
          <ShowMore
            hidden={linkRows.hidden}
            expanded={!!expanded.links}
            total={links.length}
            cap={SECTION_CAP}
            onToggle={() => toggle('links')}
          />
        </Section>
      ) : null,
  }
  // What else listens on this machine is no reason for a card in every chat;
  // a server another chat left behind is, or nobody could stop it.
  const chatsServers =
    ownServers > 0 ||
    servers.others.some((program) => program.servers[0].session_id)
  if (serversKnown && chatsServers)
    groups.servers = (
      <ServersSection
        servers={servers}
        agentNames={agentNames}
        chatTitles={chatTitles}
      />
    )
  if (hasLimits(limits)) groups.limits = <LimitsSection limits={limits} />
  if (contextSnapshot)
    groups.context = <ContextWindowSection snapshot={contextSnapshot} />
  // The common sections' counts: the empty pane, and the phone drawer's chips.
  const commonCounts = {
    checklists: finishedChecklists.length,
    subagents: related.total,
    prs: listedPrs.length + otherLinked.length,
    links: links.length,
    attachments: attachmentCount,
    images: images.length,
    servers: ownServers,
    total:
      ownServers +
      finishedChecklists.length +
      related.total +
      listedPrs.length +
      otherLinked.length +
      links.length +
      attachmentCount +
      images.length,
  }
  // A chip whose section emptied (a new chat, a list not read yet) is gone:
  // back to All, or the pane would stay blank with no chip to press.
  const filteredEmpty = filter !== 'all' && commonCounts[filter] === 0
  useEffect(() => {
    if (filteredEmpty) setFilter('all')
  }, [filteredEmpty])
  for (const section of workerSections) {
    groups[section.id] = (
      <WorkerSection
        key={section.registrationId}
        section={section}
        sessionId={conversation.id}
        workingDir={workingDir ?? undefined}
        active={active}
        isStreaming={conversation.status === 'working'}
        observers={
          section.observes ? observersFor(section.observes) : undefined
        }
        onDrawsObservers={onDrawsObservers}
        onOpenObserver={setOpenObserverId}
        onRemoveObserver={(id) =>
          setConfirmObserver(
            liveObservers.find((observer) => observer.id === id) ?? null,
          )
        }
        onEmpty={setWorkerSectionEmpty}
      />
    )
  }
  /** Drawn or not: some sections stand there with nothing in them. */
  const emptySections = new Set([
    ...PROJECT_ITEMS.map(({ id }) => id).filter((id) => emptyRows[id]),
    ...(workingDir ? [] : ['project']),
    ...(tracking.items.length > 0 ? [] : ['tracking']),
    // Servers may show other chats' alone.
    ...COMMON_SECTIONS.filter(
      (id) => id !== 'servers' && commonCounts[id] === 0,
    ),
    ...emptyWorkerSections,
    ...order.map(({ id }) => id).filter((id) => !groups[id]),
  ])
  const emptyKey = [...emptySections].sort().join('\0')
  // biome-ignore lint/correctness/useExhaustiveDependencies: emptyKey stands for `emptySections`
  useEffect(() => {
    onEmptySections?.(emptySections)
  }, [emptyKey, onEmptySections])
  const allHidden = allSectionsHidden(order, hiddenSections)
  const nothingShown = order.every(
    ({ id }) => hiddenSections.has(id) || emptySections.has(id),
  )

  return (
    <SectionMover.Provider value={onMove}>
      {/* biome-ignore lint/a11y/noStaticElementInteractions: a right-click is a second way to the list; its button is the first */}
      <div
        ref={panelRef}
        data-reorder-list=""
        onContextMenu={(event) => {
          if (!onChooseSections || keepsOwnMenu(event)) return
          event.preventDefault()
          onChooseSections({ x: event.clientX, y: event.clientY })
        }}
        className="@container/context flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto px-2 pt-1 pb-3"
      >
        {phone && commonCounts.total > 0 ? (
          <div
            role="toolbar"
            aria-label="Show"
            // The chip pressed now, for tests and reviewers: all, checklists,
            // subagents (Related chats), prs, links, attachments or images (each
            // chip says it too, with aria-pressed; each section is a region
            // named by its label).
            data-context-filter={filter}
            className="-mx-2 flex shrink-0 gap-1.5 overflow-x-auto px-2 pb-1"
          >
            {(['all', ...COMMON_SECTIONS] as const).map((id) => {
              const count = id === 'all' ? null : commonCounts[id]
              if (count === 0) return null
              const selected = filter === id
              return (
                <Pressable
                  key={id}
                  // Not the section's own header, which also reads "Links 2"
                  // and folds the section: chips sit in the "Show" toolbar.
                  data-context-chip={id}
                  aria-pressed={selected}
                  onClick={() => setFilter(id)}
                  className={cn(
                    'flex h-control-lg shrink-0 items-center gap-1.5 rounded-md px-3 text-sm',
                    selected
                      ? 'bg-surface-selected text-ink hover:bg-surface-active'
                      : 'bg-surface text-ink-faint hover:bg-surface-active',
                  )}
                >
                  {id === 'all' ? 'All' : FILTER_LABELS[id]}
                  {count !== null ? (
                    <span className="font-mono text-xs tabular-nums">
                      {count}
                    </span>
                  ) : null}
                </Pressable>
              )
            })}
          </div>
        ) : null}
        {allHidden ? (
          <Row
            icon={<SlidersHorizontal aria-hidden />}
            label="Choose what to show"
            onActivate={() => {
              const row = chooseRef.current?.getBoundingClientRect()
              onChooseSections?.({ x: row?.left ?? 0, y: row?.bottom ?? 0 })
            }}
            ref={chooseRef}
          />
        ) : nothingShown && filter === 'all' ? (
          <EmptyState
            compact
            icon={Layers}
            title="Nothing gathered yet"
            description="Links, files, images, agents and pull requests from this conversation show up here."
          />
        ) : null}
        {landBlocked && workingDir ? (
          <StatusPanel
            variant="warn"
            role="status"
            icon={<TriangleAlert className="h-full w-full" />}
            headline="Landing blocked"
            detail="The worktree conflicts with its base. Resolve the conflicts, then land again."
            action={
              <Button
                variant="secondary"
                onClick={() => openSourceControl(workingDir)}
              >
                Open changes
              </Button>
            }
          />
        ) : null}

        {order.map((section) =>
          hiddenSections.has(section.id) ||
          (filter !== 'all' &&
            section.id !== filter &&
            !(section.id === 'project' && folder?.controls)) ? null : (
            <Fragment key={section.id}>{groups[section.id] ?? null}</Fragment>
          ),
        )}

        <ObserverDetailDialog
          observer={openObserver}
          ended={
            openObserver !== null && observerListing.ended.has(openObserver.id)
          }
          events={
            openObserver
              ? (observerListing.eventsOf.get(openObserver.id) ?? [])
              : []
          }
          busy={openObserver !== null && busyObserverId === openObserver.id}
          onOpenChange={(open) => {
            if (!open) setOpenObserverId(null)
          }}
          onDispose={(id) => void dispose(id)}
        />
        <ConfirmDialog
          open={confirmObserver !== null}
          onOpenChange={(open) => {
            if (!open) setConfirmObserver(null)
          }}
          title="Remove this observer?"
          description="Nothing will notify this chat from it afterwards."
          confirmLabel="Remove"
          tone="danger"
          onConfirm={() => {
            if (confirmObserver) void dispose(confirmObserver.id)
            setConfirmObserver(null)
          }}
        />
        {mergeDialog}
        {taskNotice}
        <LiveRegion announcement={announcement} />
      </div>
    </SectionMover.Provider>
  )
}

/** A set of ids, changed one by one; the same set while nothing changes. */
function useIdSet(): [
  ReadonlySet<string>,
  (id: string, include: boolean) => void,
] {
  const [ids, setIds] = useState<ReadonlySet<string>>(() => new Set())
  const set = useCallback((id: string, include: boolean) => {
    setIds((current) => {
      if (current.has(id) === include) return current
      const next = new Set(current)
      if (include) next.add(id)
      else next.delete(id)
      return next
    })
  }, [])
  return [ids, set]
}

/** The status dot of a board column: the default columns' meaning. */
function columnTone(status: string): 'accent' | 'warn' | 'ok' | 'ink' {
  if (status === 'in_progress') return 'accent'
  if (status === 'in_review') return 'warn'
  if (status === 'done') return 'ok'
  return 'ink'
}

/**
 * One ticket the chat touched: opens the board's own ticket page beside the
 * chat. A mentioned ticket reads quieter; a deleted one is struck through.
 */
function TicketItem({ row }: { row: TicketRow }) {
  const { ticket } = row
  const deleted = ticket.deletedAt !== null
  const status = deleted ? 'Deleted' : row.status
  return (
    <Row
      icon={<Ticket aria-hidden />}
      label={
        <span
          className={cn(
            (deleted || (!row.action && !row.by)) && 'text-ink-faint',
            deleted && 'line-through',
          )}
        >
          {ticket.title}
        </span>
      }
      title={`${ticket.key} · ${ticket.title}`}
      ariaLabel={`Open ${ticket.key} ${ticket.title} in a new panel (${status}${
        ticket.priority === 'urgent' || ticket.priority === 'high'
          ? `, ${ticket.priority} priority`
          : ''
      })`}
      onActivate={() =>
        requestPanelOpen({
          pageId: 'kanban-ticket',
          context: { id: ticket.key },
        })
      }
      description={
        <>
          <span className="font-mono">{ticket.key} ·</span>
          {deleted ? null : <StatusDot tone={columnTone(ticket.status)} />}
          <span className="text-ink">{status}</span>
          <span className="truncate">
            · <LiveText read={() => ticketTouchText(row)} />
          </span>
        </>
      }
      meta={
        ticket.priority === 'urgent' ? (
          <ChevronsUp
            role="img"
            aria-label="Urgent priority"
            className="size-4 text-alert"
          />
        ) : ticket.priority === 'high' ? (
          <ChevronUp
            role="img"
            aria-label="High priority"
            className="size-4 text-warn"
          />
        ) : null
      }
      actions={<CopyAction text={ticket.key} label={`Copy ${ticket.key}`} />}
    />
  )
}

/** `just now`, `12m ago`. */
function agoText(at: number): string {
  const ago = formatRelative(at)
  return ago === 'just now' ? ago : `${ago} ago`
}

/** `moved here 12m ago`, the sub-agent's name, or `mentioned`. */
function ticketTouchText(row: TicketRow): string {
  if (row.action) {
    return `${row.action} here ${agoText(row.at)}`
  }
  return row.by ?? 'mentioned'
}

/** What a row says once GitHub merges it by itself. */
const ARMED = 'merge when ready'

/** Nobody answered for the pull request, or never for its checks. */
function checksUnavailable({ checks, checksRead, failedAt }: PullRequestRow) {
  return checksRead === false && (!checks || failedAt !== undefined)
}

/** The counts, or one word where only the state is known. */
function checksText(pr: PullRequestRow): string | null {
  const { counts, checks, checksOld } = pr
  // Neither "none" nor what they were: nobody knows.
  if (checksUnavailable(pr)) return 'Checks unavailable'
  if (!checks) return null
  const text = counts
    ? checksLabel(counts)
    : checks === 'fail'
      ? 'checks failing'
      : checks === 'pending'
        ? 'checks running'
        : 'checks passed'
  return checksOld ? `last known: ${text}` : text
}

function PullRequestFacts({
  pr,
  linked,
}: {
  pr: PullRequestRow
  linked: boolean
}) {
  const checks = checksText(pr)
  return (
    <>
      {/* First: the line is cut at its end, and this is what changes. Only
          the checks give way for the words of a click that was a decision. */}
      {checks || pr.autoMerge ? (
        <span className="flex max-w-full shrink-0 items-center gap-1.5">
          {pr.checks && !checksUnavailable(pr) ? (
            <ChecksDot
              state={pr.checks}
              running={pr.checks === 'pending' || (pr.counts?.running ?? 0) > 0}
              old={pr.checksOld}
            />
          ) : null}
          {checks ? (
            <span className="min-w-0 truncate text-ink tabular-nums">
              {checks}
            </span>
          ) : null}
          {pr.autoMerge ? (
            <span className="shrink-0 text-ink">
              {checks ? '· ' : ''}
              {ARMED}
            </span>
          ) : null}
        </span>
      ) : null}
      {/* One line high: without room for both counts they wrap out of sight
          together, since half of them would say that nothing was removed. */}
      <span className="flex max-h-[1lh] min-w-0 flex-wrap items-center gap-x-1.5 overflow-hidden">
        <span className="min-w-0 truncate font-mono">
          #{pr.number} · {pr.state}
          {linked ? ' · linked' : pr.mentioned ? ' · mentioned' : ''}
        </span>
        {pr.additions !== null && pr.deletions !== null ? (
          <span className="flex shrink-0 items-center gap-1.5">
            <span className={cn(deltaClassName, 'text-diff-addition')}>
              +{pr.additions}
            </span>
            <span className={cn(deltaClassName, 'text-diff-deletion')}>
              −{pr.deletions}
            </span>
          </span>
        ) : null}
      </span>
    </>
  )
}

/** The pull requests taken off this chat's list, each with its way back. */
function DismissedPullRequests({
  dismissed,
  onRestore,
}: {
  dismissed: readonly { key: string; title?: string }[]
  /** Absent where the chat can't be changed. */
  onRestore?: (key: string) => void
}) {
  const [open, setOpen] = useState(false)
  if (dismissed.length === 0 || !onRestore) return null
  return (
    <>
      <Row
        icon={
          <ChevronDown
            aria-hidden
            className={open ? undefined : '-rotate-90'}
          />
        }
        label={`Show dismissed · ${dismissed.length}`}
        aria-expanded={open}
        onActivate={() => setOpen((current) => !current)}
      />
      {open
        ? dismissed.map(({ key, title }) => (
            <Row
              key={key}
              icon={<GitPullRequest aria-hidden />}
              label={title ?? key}
              suffix={title ? key : undefined}
              ariaLabel={`Show ${key} again`}
              onActivate={() => onRestore(key)}
            />
          ))
        : null}
    </>
  )
}

type MenuAction = PullRequestAction | 'merge-when-ready'
type PrAction = MenuAction | 'merge'

/**
 * A pull request's actions. Auto-fix and merge when ready show their state
 * as a check; one that cannot run says why beside it.
 */
function PullRequestMenu({
  pr,
  busy,
  newChatTask,
  canMerge,
  canWrite,
  onTopOf,
  queues,
  onOpen,
  autoFix,
  autoFixAvailable,
  onViewChanges,
  onAction,
  onAutoFix,
  linked,
  onDismiss,
  onShow,
  onWatch,
}: {
  /** Linked to the chat, rather than found by its branch or a mention. */
  linked: boolean
  /** Absent while it is watched, or where nobody can. */
  onWatch?: () => void
  /** "Show in conversation", when the PR was named in a loaded row or entry. */
  onShow?: () => void
  pr: PullRequestRow
  busy: boolean
  /** What the row's "Fix" or "Resolve" does, in a new chat. */
  newChatTask?: { label: string; onSelect: () => void }
  /** The row's button merges it now. */
  canMerge: boolean
  canWrite: boolean
  /** The open pull request it is built on. */
  onTopOf?: number
  /** The branch it goes into has a merge queue. */
  queues: boolean
  onOpen: () => void
  autoFix: boolean
  autoFixAvailable: boolean
  onViewChanges: () => void
  onAction: (action: MenuAction) => void
  onAutoFix: (on: boolean) => void
  onDismiss?: () => void
}) {
  const live = pr.state === 'open' || pr.state === 'draft'
  const draft = pr.state === 'draft'
  // Why an item cannot run: shown beside it and read as its description,
  // never as part of its name.
  const ids = useId()
  const reason = (key: string, text: string | null) =>
    text ? (
      <span id={`${ids}-${key}`} className="ml-auto pl-3 text-meta">
        {text}
      </span>
    ) : null
  const autoFixReason = autoFixAvailable ? null : 'needs gh'
  const old = whyOld(pr)
  return (
    <DropdownMenu
      onOpenChange={(open) => {
        if (open) onOpen()
      }}
    >
      <Tooltip>
        <TooltipTrigger
          render={
            <DropdownMenuTrigger asChild>
              <Pressable
                className={uiClasses.treeItemAction}
                aria-label={`Actions for ${pr.repo}#${pr.number}`}
                // Not `disabled`: the closing menu gives it the focus back.
                aria-busy={busy || undefined}
                onClick={(event) => event.stopPropagation()}
              >
                <EllipsisVertical aria-hidden />
              </Pressable>
            </DropdownMenuTrigger>
          }
        />
        <TooltipContent side="bottom">More actions</TooltipContent>
      </Tooltip>
      <DropdownMenuContent align="end">
        <DropdownMenuItem onSelect={() => openLink(pr.url)}>
          <ExternalLink aria-hidden className="size-4 text-ink-faint" />
          Open on GitHub
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => void copyTextToClipboard(pr.url)}>
          <Copy aria-hidden className="size-4 text-ink-faint" />
          Copy link
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={onViewChanges}>
          <FileDiff aria-hidden className="size-4 text-ink-faint" />
          View changes
        </DropdownMenuItem>
        {onShow ? (
          <DropdownMenuItem onSelect={onShow}>
            {menuIcons.show}
            Show in conversation
          </DropdownMenuItem>
        ) : null}
        {live ? (
          <>
            <DropdownMenuSeparator />
            {onWatch ? (
              <DropdownMenuItem disabled={busy} onSelect={onWatch}>
                <Eye aria-hidden className="size-4 text-ink-faint" />
                Watch for changes
              </DropdownMenuItem>
            ) : null}
            {newChatTask ? (
              <DropdownMenuItem
                disabled={busy || old !== null}
                aria-describedby={old ? `${ids}-new` : undefined}
                onSelect={newChatTask.onSelect}
              >
                <Plus aria-hidden className="size-4 text-ink-faint" />
                {newChatTask.label}
                {reason('new', old)}
              </DropdownMenuItem>
            ) : null}
            <DropdownMenuCheckboxItem
              box
              checked={autoFix}
              disabled={!autoFixAvailable || busy}
              aria-label="Auto-fix"
              aria-describedby={autoFixReason ? `${ids}-fix` : undefined}
              onCheckedChange={(on) => onAutoFix(on === true)}
            >
              Auto-fix
              {reason('fix', autoFixReason)}
            </DropdownMenuCheckboxItem>
            <MergeWhenReadyItem
              pr={pr}
              canWrite={canWrite}
              canMerge={canMerge}
              busy={busy}
              onTopOf={onTopOf}
              queues={queues}
              onTurnOn={() => onAction('merge-when-ready')}
              onTurnOff={() => onAction('cancel-merge-when-ready')}
            />
            <DropdownMenuItem
              disabled={!canWrite || busy || old !== null}
              aria-describedby={old ? `${ids}-draft` : undefined}
              onSelect={() => onAction(draft ? 'ready' : 'draft')}
            >
              {draft ? (
                <GitPullRequest aria-hidden className="size-4 text-ink-faint" />
              ) : (
                <GitPullRequestDraft
                  aria-hidden
                  className="size-4 text-ink-faint"
                />
              )}
              {draft ? 'Ready for review' : 'Convert to draft'}
              {reason('draft', old)}
            </DropdownMenuItem>
          </>
        ) : null}
        {onDismiss ? (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuItem onSelect={onDismiss}>
              <EyeOff aria-hidden className="size-4 text-ink-faint" />
              {linked ? 'Unlink' : 'Dismiss'}
            </DropdownMenuItem>
          </>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

/** `3 worked here · 2 mentioned`, leaving out the parts that are zero. */
function plural(parts: [number, string, string][]): string | null {
  const text = parts
    .filter(([n]) => n > 0)
    .map(([n, one, many]) => `${n} ${n === 1 ? one : many}`)
    .join(' · ')
  return text || null
}

/** How long the branch's control may take to draw what the caret goes to. */
const BRANCH_COMES_MS = 2000

/**
 * "Change branch" from the palette: the caret goes to the branch's control. An
 * ask made while the section is folded or out of sight waits.
 */
function BranchAsk({
  anchor,
  asked,
  onTaken,
}: {
  anchor: RefObject<HTMLDivElement | null>
  asked: boolean
  onTaken: () => void
}) {
  const onTakenRef = useRef(onTaken)
  onTakenRef.current = onTaken
  useEffect(() => {
    if (!asked) return
    let frame = 0
    const take = () => {
      // A drawer that stayed mounted while closed is still hidden for a
      // moment, and nothing hidden takes the focus.
      if (anchor.current?.closest('[hidden]')) {
        frame = requestAnimationFrame(take)
        return
      }
      // Its control may still be reading the branches.
      const found = focusProjectControl(
        anchor.current?.closest('section') ?? null,
      )
      if (found || performance.now() > until) onTakenRef.current()
      else frame = requestAnimationFrame(take)
    }
    const until = performance.now() + BRANCH_COMES_MS
    take()
    // Whoever goes on by hand meanwhile keeps the place they went to.
    const leave = () => onTakenRef.current()
    document.addEventListener('keydown', leave, true)
    document.addEventListener('pointerdown', leave, true)
    return () => {
      cancelAnimationFrame(frame)
      document.removeEventListener('keydown', leave, true)
      document.removeEventListener('pointerdown', leave, true)
    }
  }, [asked, anchor])
  return null
}

/**
 * A worker's section: the panel's header around the worker's body, which
 * reports the count, brief and live mark and leaves the section out while
 * empty.
 */
function WorkerSection({
  section,
  sessionId,
  workingDir,
  active,
  isStreaming,
  observers,
  onDrawsObservers,
  onOpenObserver,
  onRemoveObserver,
  onEmpty,
}: {
  section: RegisteredContextSection
  sessionId: string
  workingDir?: string
  active: boolean
  isStreaming: boolean
  /** The observers this section asked for; none for one that asks for none. */
  observers?: readonly ContextSectionObserver[]
  onDrawsObservers: (id: string, draws: boolean) => void
  onOpenObserver: (id: string) => void
  onRemoveObserver: (id: string) => void
  onEmpty: (id: string, empty: boolean) => void
}) {
  const [summary, setSummary] = useState<ContextSectionSummary>({})
  const draws = summary.observers === true
  // Before the paint, so that no row stands in both lists for a frame.
  useLayoutEffect(() => {
    onDrawsObservers(section.id, draws)
    return () => onDrawsObservers(section.id, false)
  }, [onDrawsObservers, section.id, draws])
  const empty = summary.empty === true
  useEffect(() => {
    onEmpty(section.id, empty)
    return () => onEmpty(section.id, false)
  }, [onEmpty, section.id, empty])
  const open = !useFoldedGroups().has(section.id)
  const Body = section.render
  return (
    <Section
      id={section.id}
      label={section.title}
      source={sectionSource(section)}
      count={summary.count}
      hidden={empty}
      keepMounted
      extra={
        summary.live ? (
          <span className="flex items-center gap-1.5 text-meta font-normal text-ink">
            <StatusDot tone="accent" pulse />
            {summary.live}
          </span>
        ) : null
      }
      brief={
        summary.brief ? (
          <>
            {summary.tone ? <StatusDot tone={summary.tone} /> : null}
            <span className="truncate text-ink">{summary.brief}</span>
          </>
        ) : null
      }
    >
      <Body
        sessionId={sessionId}
        workingDir={workingDir}
        active={active}
        open={open}
        isStreaming={isStreaming}
        setSummary={setSummary}
        observers={observers}
        openObserver={onOpenObserver}
        removeObserver={onRemoveObserver}
      />
    </Section>
  )
}

/** A row that opens a web address, with everything a link does. */
function WebRow({ url, ...row }: RowProps & { url: string }) {
  const { handlers, menu } = useWebLink(url)
  const onItemOpened = useContext(WhenItemOpens)
  return (
    <>
      <Row
        {...row}
        {...handlers}
        onClick={(event) => {
          const { metaKey, ctrlKey, shiftKey, altKey } = event
          const plain = !(metaKey || ctrlKey || shiftKey || altKey)
          /** Beside the chat, where the page of it can show it. */
          if (plain && openItemHere(url)) {
            event.preventDefault()
            onItemOpened()
          }
          handlers.onClick(event)
        }}
        onMouseDown={(event) => {
          // Else the browser begins to scroll.
          if (isOwn(event) && event.button === 1) event.preventDefault()
        }}
        onAuxClick={(event) => {
          if (isOwn(event)) handlers.onAuxClick(event)
        }}
      />
      {menu}
    </>
  )
}

function CopyAction({ text, label }: { text: string; label: string }) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <TreeItemAction
            aria-label={label}
            onClick={(event) => {
              event.stopPropagation()
              void copyTextToClipboard(text)
            }}
          >
            <Copy aria-hidden />
          </TreeItemAction>
        }
      />
      <TooltipContent side="bottom">{label}</TooltipContent>
    </Tooltip>
  )
}

/** How each change reads: its letter, tone and word. */
const CHANGE_STATUS: Record<
  GitFileChange['status'],
  { letter: string; tone: string; word: string }
> = {
  created: { letter: 'A', tone: 'text-diff-addition', word: 'created' },
  modified: { letter: 'M', tone: 'text-warn', word: 'modified' },
  deleted: { letter: 'D', tone: 'text-diff-deletion', word: 'deleted' },
  renamed: { letter: 'R', tone: 'text-accent-ink', word: 'renamed' },
}

/**
 * One changed file: its status letter, its name and folder, the lines it
 * added and removed. It opens in the IDE; a deleted one opens the
 * repository's Source control, where its diff still is.
 */
function ChangeRow({ file, root }: { file: GitFileChange; root: string }) {
  const status = CHANGE_STATUS[file.status]
  const slash = file.path.lastIndexOf('/')
  const name = slash === -1 ? file.path : file.path.slice(slash + 1)
  const folder = slash === -1 ? undefined : file.path.slice(0, slash)
  return (
    <Row
      icon={
        <span
          aria-hidden
          className={cn(
            'inline-flex size-4 items-center justify-center font-mono text-xs font-medium',
            status.tone,
          )}
        >
          {status.letter}
        </span>
      }
      label={name}
      suffix={folder}
      title={file.from ? `${file.from} → ${file.path}` : file.path}
      ariaLabel={`${file.path}, ${status.word}`}
      onActivate={() =>
        file.status === 'deleted'
          ? openSourceControl(root)
          : requestPanelOpen({
              pageId: 'ide',
              context: { type: 'file', path: `${root}/${file.path}` },
            })
      }
      meta={
        file.added !== null || file.removed !== null ? (
          <>
            {file.added ? (
              <span className={cn(deltaClassName, 'text-diff-addition')}>
                +{file.added}
              </span>
            ) : null}
            {file.removed ? (
              <span className={cn(deltaClassName, 'text-diff-deletion')}>
                −{file.removed}
              </span>
            ) : null}
          </>
        ) : undefined
      }
    />
  )
}

const FILE_ICONS: [RegExp, typeof FileIcon][] = [
  [/\.(pdf|md|txt|docx?)$/i, FileText],
  [/\.(csv|tsv|xlsx?)$/i, FileSpreadsheet],
  [/\.(html?|json|jsx?|tsx?|css|ya?ml|toml|sh|py|rs)$/i, FileCode],
]

/**
 * A file of the conversation. A written one opens in the IDE and copies its
 * path; an attachment downloads its stored original.
 */
function FileRow({
  file,
  sessionId,
  menu = [],
}: {
  file: ChatFile
  sessionId: string
  /** Entries after the row's own ("Show in conversation"). */
  menu?: readonly ItemMenuEntry[]
}) {
  const Icon =
    FILE_ICONS.find(([pattern]) => pattern.test(file.name))?.[1] ?? FileIcon
  const stored = file.attachment?.attachmentId
  const size =
    file.size !== null ? (
      <span className={uiClasses.treeItemMeta}>{formatSize(file.size)}</span>
    ) : null
  if (file.attachment) {
    const open = stored
      ? () =>
          // ponytail: a failed download stays quiet here; the chip in
          // the transcript shows why.
          void downloadStoredAttachment(sessionId, stored, file.name).catch(
            () => {},
          )
      : undefined
    const share = shareEntry(sessionId, stored, file.name)
    const entries: ItemMenuEntry[] = [
      ...(open
        ? [{ label: 'Open', icon: menuIcons.open, onSelect: open }]
        : []),
      ...(share ? [share] : []),
      ...menu,
    ]
    return (
      <Row
        icon={<Icon aria-hidden />}
        label={file.name}
        description="Attached"
        ariaLabel={stored ? `Download ${file.name}` : file.name}
        onActivate={open}
        meta={size}
        actions={
          entries.length > 0 ? (
            <ItemMenu label={`Actions for ${file.name}`} entries={entries} />
          ) : undefined
        }
      />
    )
  }
  return (
    <Row
      icon={<Icon aria-hidden />}
      label={file.name}
      title={file.path}
      ariaLabel={`Open ${file.name} in the IDE`}
      description={
        <>
          <span className="shrink-0">
            Written <LiveText read={() => agoText(file.at)} /> ·
          </span>
          <span className="truncate font-mono text-ink-ghost">
            {parentDir(file.path)}
          </span>
        </>
      }
      onActivate={() => openChatFile({ path: file.path }, null)}
      meta={size}
      actions={
        <>
          <CopyAction text={file.path} label="Copy path" />
          {menu.length > 0 ? (
            <ItemMenu label={`Actions for ${file.name}`} entries={menu} />
          ) : null}
        </>
      }
    />
  )
}

/**
 * One picture of the conversation, square-cropped; opens in the viewer. A
 * picture whose bytes stayed in the session store loads when it scrolls into
 * view, the same way its chip in the transcript does. Kept for injected
 * callers; the pane's own grid is `ImageGrid` (context-items-rows).
 */
export function ImageTile({
  image,
  sessionId,
}: {
  image: Attachment
  sessionId: string
}) {
  const lazy = isLazyImage(image, sessionId)
  const stored = useLazyAttachment(sessionId, image.attachmentId, lazy)
  const viewer = useImageViewer()
  const src =
    image.dataUrl ??
    (stored.state.phase === 'ready' ? stored.state.dataUrl : undefined)
  return (
    <div
      ref={lazy ? stored.ref : undefined}
      className="aspect-square min-w-0 overflow-hidden rounded-sm bg-surface"
    >
      <ImageThumbnailButton
        title={image.name}
        onClick={() => (src ? viewer.show() : stored.request())}
        className="flex size-full items-center justify-center"
      >
        {src ? (
          <img
            src={src}
            alt=""
            className="size-full object-cover outline -outline-offset-1 outline-foreground/10"
          />
        ) : (
          <ImageIcon aria-hidden className="size-4 text-ink-faint" />
        )}
      </ImageThumbnailButton>
      <ImageViewer
        open={viewer.open}
        onOpenChange={viewer.setOpen}
        src={src}
        alt={image.name}
        title={image.name}
      />
    </div>
  )
}
