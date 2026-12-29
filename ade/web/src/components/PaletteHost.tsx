/**
 * The console-side palette rows, and where each one goes.
 *
 * It lives inside the conversations provider because chats are one of the
 * things you search for; everything else it needs (the workspace, the settings
 * overlay, the theme) arrives as props from `App`, which also owns the
 * shortcut that opens it.
 */

import {
  AppWindow,
  ArrowDown,
  ArrowLeftToLine,
  ArrowRightToLine,
  ArrowUp,
  ChevronLeft,
  ChevronRight,
  Download,
  Eye,
  EyeOff,
  FolderPlus,
  Keyboard,
  LayoutGrid,
  Link,
  type LucideIcon,
  Maximize2,
  Moon,
  PanelLeft,
  PanelRight,
  Plus,
  Settings,
  Sparkles,
  SquarePen,
  Sun,
  X,
} from '@iii-workers/icons'
import { memo, useCallback, useEffect, useMemo, useRef } from 'react'
import { flushSync } from 'react-dom'
import { CommandPalette } from '@/components/CommandPalette'
import { ModelLibraryHost } from '@/components/chat/ModelLibraryHost'
import { formatProviderLabel } from '@/components/chat/model-picker-presentation'
import { ProviderIcon } from '@/components/chat/ProviderIcon'
import {
  AddProjectPage,
  type AddProjectPageHandle,
} from '@/components/projects/add-project/AddProjectPage'
import { listProjectSources } from '@/components/projects/add-project/sources'
import { useAddProjectHost } from '@/components/projects/add-project/use-add-project-host'
import { newChatPage } from '@/components/projects/new-chat-page'
import { ProjectCloneToastCoordinator } from '@/components/projects/ProjectCloneToastCoordinator'
import {
  RegistrySearch,
  useRegistryProviders,
} from '@/components/RegistrySearch'
import { useScreenOptions } from '@/components/workspace/use-screen-options'
import { useChatProjects } from '@/hooks/use-chat-projects'
import { useRelativeClock } from '@/hooks/use-relative-clock'
import { add as addDialogTitle } from '@/lib/agent-registry-words'
import { useRecentFolderPaths } from '@/lib/backend/folders'
import { setBroadcasting, useBroadcasting } from '@/lib/broadcast/store'
import { hideSideChats } from '@/lib/chat-aside'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import { chatLink } from '@/lib/chat-link'
import type { ChatMove } from '@/lib/chat-requests'
import {
  type ChatHit,
  requestChatDialog,
  requestChatShown,
  requestFindInChat,
  requestProjectChat,
} from '@/lib/chat-requests'
import { useChatWindowEntry, useChatWindows } from '@/lib/chat-windows-context'
import { copyTextToClipboard } from '@/lib/clipboard'
import { useConversationsCtx } from '@/lib/conversations-context'
import { shortcutPlatform } from '@/lib/keybindings/bindings'
import { useShortcutLabels } from '@/lib/keybindings/chord'
import { type KeybindingActionId, keybinding } from '@/lib/keybindings/registry'
import { requestModelLibrary } from '@/lib/model-library/open'
import { placeBeside } from '@/lib/new-chat-places'
import {
  checkChromiumMissing,
  useChromiumMissing,
} from '@/lib/onboarding/chromium'
import {
  requestOnboardingWizard,
  SETUP_WIZARD_KEYWORDS,
} from '@/lib/onboarding/open'
import { offeredPageCommands, usePageCommands } from '@/lib/page-commands'
import { chatSearchEntries } from '@/lib/palette/chat-search'
import { useNewChatQuestion } from '@/lib/palette/new-chat-page'
import type { PalettePage } from '@/lib/palette/open-request'
import { projectSourceEntries } from '@/lib/palette/project-sources'
import { projectEntries } from '@/lib/palette/projects'
import { usePaletteSources } from '@/lib/palette/providers'
import { settingEntries } from '@/lib/palette/settings'
import type { PaletteEntry, PaletteLiveSearch } from '@/lib/palette/sources'
import { type HeldChats, withUnlistedChats } from '@/lib/palette/unlisted-chats'
import { formatRelative } from '@/lib/relative-age'
import {
  getSession,
  type SessionSearchHit,
  searchSessions,
} from '@/lib/sessions/api'
import { useExtPages } from '@/lib/ui-slots'
import {
  providerIdForRegistryWorker,
  registryWorkerMatchesProvider,
} from '@/lib/workers-registry'
import {
  type TabScreen,
  tabColumns,
  tabLabel,
  type WorkspaceTab,
} from '@/lib/workspace-tabs'
import { useGeneralSearchFields } from '@/pages/Configuration/lib/use-general-search-fields'
import { setPendingWorkerSearch } from '@/pages/Workers/pending-selection'
import type { Conversation } from '@/types/chat'

/** The workspace actions the palette duplicates from the shortcut registry,
 *  in the order they read. Titles and keywords come from the registry so the
 *  palette, the shortcut overlay and the key itself all say the same thing. */
type WorkspaceActionId = Extract<
  KeybindingActionId,
  | 'workspace.create'
  | 'panel.split'
  | 'panel.splitLeft'
  | 'panel.next'
  | 'panel.previous'
  | 'panel.full'
  | 'workspace.next'
  | 'workspace.previous'
  | 'workspace.close'
>

const WORKSPACE_ACTIONS: ReadonlyArray<{
  id: WorkspaceActionId
  detail: string
  /** The glyph the same control wears elsewhere: the tab strip's plus and
   *  close, the panel edges, the arrows that step between them. */
  icon: LucideIcon
}> = [
  { id: 'workspace.create', detail: 'Open an empty workspace', icon: Plus },
  {
    id: 'panel.split',
    detail: 'Add an empty panel on the right',
    icon: PanelRight,
  },
  {
    id: 'panel.splitLeft',
    detail: 'Add an empty panel on the left',
    icon: PanelLeft,
  },
  {
    id: 'panel.next',
    detail: 'Move focus to the panel on the right',
    icon: ArrowRightToLine,
  },
  {
    id: 'panel.previous',
    detail: 'Move focus to the panel on the left',
    icon: ArrowLeftToLine,
  },
  {
    id: 'panel.full',
    detail: 'Fill the workspace with this panel; again brings the others back',
    icon: Maximize2,
  },
  {
    id: 'workspace.next',
    detail: 'Switch to the workspace on the right',
    icon: ChevronRight,
  },
  {
    id: 'workspace.previous',
    detail: 'Switch to the workspace on the left',
    icon: ChevronLeft,
  },
  { id: 'workspace.close', detail: 'Close the current workspace', icon: X },
]

/** First-party pages with a go-to chord; injected pages have no stable letter. */
const PAGE_ACTIONS: Partial<Record<string, KeybindingActionId>> = {
  chat: 'page.chat',
  workers: 'page.workers',
  traces: 'page.traces',
}

/** As many as `session::search` gives: side chats are taken out afterwards, and
 *  each repeats what its conversation says. */
const CHAT_HITS = 100
/** The best few of the archive, which stand below every other chat. */
const ARCHIVED_ROWS = 10

/** The chats this client holds, and which of them search may show. */
function heldChats(conversations: readonly Conversation[]): HeldChats {
  const shown = hideSideChats(conversations).filter((c) => !c.draft)
  return {
    shown: new Map(
      shown.map(({ id, title, updatedAt }) => [id, { id, title, updatedAt }]),
    ),
    ids: new Set(conversations.map((conversation) => conversation.id)),
  }
}
const NO_CHATS: Conversation[] = []
const NO_ENTRIES: PaletteEntry[] = []

function capitalised(text: string): string {
  return text.length === 0 ? text : text[0].toUpperCase() + text.slice(1)
}

export interface PaletteWorkspace {
  tabs: readonly WorkspaceTab[]
  activeTabId: string
  activate: (id: string) => void
  /** False at the configured tab limit: the create row is not offered. */
  canCreate: boolean
  create: () => void
  close: (id: string) => void
  step: (delta: 1 | -1) => void
  split: (side: 'left' | 'right') => void
  /** Fill the tab with the pane in use, or bring the others back. */
  toggleFullPane: () => void
  focusPane: (delta: 1 | -1) => void
}

export interface PaletteHostProps {
  /** Owned by `App`, which dispatches `palette.toggle` from the keybinding
   *  registry and hands the phone header the same opener. */
  open: boolean
  onOpenChange: (open: boolean) => void
  openScreen: (screen: TabScreen) => void
  workspace: PaletteWorkspace
  onOpenSettings: () => void
  onOpenShortcuts: () => void
  /** Goes to another chat of the list, as its keys do. */
  onMoveToChat: (move: ChatMove) => void
  theme: 'light' | 'dark'
  onThemeChange: (theme: 'light' | 'dark') => void
  /** Text the palette opens with this time (`#` for files). */
  initialQuery?: string
  /** The page it shows instead of its search. */
  page?: PalettePage | null
  onPageChange?: (page: PalettePage | null) => void
}

const KeptPalette = memo(CommandPalette)

export function PaletteHost({
  open,
  onOpenChange,
  openScreen,
  workspace,
  onOpenSettings,
  onOpenShortcuts,
  onMoveToChat,
  theme,
  onThemeChange,
  initialQuery,
  page = null,
  onPageChange,
}: PaletteHostProps) {
  const { bindingsFor } = useShortcutLabels()
  // A pane that asks for a new chat's project borrows the window.
  const question = useNewChatQuestion()
  const { screenOptions, extPageTitles } = useScreenOptions()
  const {
    conversations,
    select,
    openConversationInPanel,
    active,
    backend,
    presentProviders,
    approvalGateAvailable,
  } = useConversationsCtx()
  const settingFields = useGeneralSearchFields(approvalGateAvailable)
  // Changes with every word of a reply, and a closed palette shows none of it.
  const listed = open ? conversations : NO_CHATS
  const broadcasting = useBroadcasting()
  const live = backend.id === 'real'
  const windows = useChatWindows()
  // The one window this palette is in, when it is a chat's own.
  const chatWindow = windows?.own ? windows : null
  const windowEntry = useChatWindowEntry(active)
  const activeTitle = active?.title
  const { projects, available: hasProjects } = useChatProjects(live)
  const capabilities = useChatCapabilities(live)
  const addProjectPage = useRef<AddProjectPageHandle>(null)
  const pageCommands = usePageCommands()
  const extPages = useExtPages()
  const sources = usePaletteSources()
  // One read each time the palette opens (reused for 30 s), so the
  // "Install Chromium" row shows only while the browser worker lacks it.
  const chromiumMissing = useChromiumMissing()
  useEffect(() => {
    if (open && live) void checkChromiumMissing()
  }, [open, live])
  const registry = useRegistryProviders({ active: open && live, cache: true })
  const registryProviders = registry.workers
  // Both land on the workers page, filtered to what was picked: a worker by
  // its name, a function by the worker that registers it, falling back to the
  // function id when the engine reported no owner.
  const openWorker = useCallback(
    (name: string) => {
      setPendingWorkerSearch(name)
      openScreen('workers')
    },
    [openScreen],
  )
  // One that isn't here can be added there.
  const openWorkerToSetUp = (name: string) => {
    setPendingWorkerSearch(name, { add: true })
    openScreen('workers')
  }
  const openFunction = useCallback(
    (functionId: string, worker: string) => {
      setPendingWorkerSearch(worker || functionId)
      openScreen('workers')
    },
    [openScreen],
  )

  // Chats are searched by what was said in them, on the server; the local
  // rows below only know titles (and only the most recent forty).
  const openChat = useCallback(
    (id: string, at: ChatHit | null = null) => {
      if (chatWindow) {
        if (id === chatWindow.own) requestFindInChat(id, at)
        else void chatWindow.goTo({ kind: 'chat', id })
        return
      }
      select(id)
      // Found by a message: the chat opens there, with its search set to it.
      requestFindInChat(id, at)
      // The chat screen may mount for this, in another workspace: its pane
      // then opens on this chat, not on the one it showed last.
      requestChatShown(id)
      openScreen('chat')
    },
    [select, openScreen, chatWindow],
  )
  // Read when an answer lands, never a dependency of the search: the list
  // changes with every token a chat streams, and a search that started over
  // each time would not answer until the chat was done.
  const conversationsRef = useRef(conversations)
  conversationsRef.current = conversations
  const liveSearch = useCallback<PaletteLiveSearch>(
    async ({ text, signal }) => {
      if (!live) return { entries: [], unread: 0 }
      const rows = async (
        hits: SessionSearchHit[],
        open: (id: string) => void,
        archived = false,
      ) => {
        if (signal.aborted) return { entries: [], unread: 0 }
        const held = heldChats(conversationsRef.current)
        const { chats, unread } = await withUnlistedChats(
          hits,
          held,
          getSession,
          signal,
        )
        return {
          entries: chatSearchEntries(hits, chats, open, archived),
          unread,
        }
      }
      const hits = await searchSessions(text, { limit: CHAT_HITS, signal })
      const found = await rows(hits, openChat)
      if (signal.aborted) return found
      const inArchive = async () => {
        const all = await searchSessions(text, {
          limit: CHAT_HITS,
          archived: 'only',
          signal,
        })
        // A session-manager from before the archive answers with every chat.
        const known = new Set(hits.map((hit) => hit.session_id))
        for (const { id } of conversationsRef.current) known.add(id)
        const { entries, unread } = await rows(
          all.filter((hit) => !known.has(hit.session_id)),
          // As a link to one opens it. The chat in front stays there.
          (id) => openConversationInPanel(id),
          true,
        )
        return { entries: entries.slice(0, ARCHIVED_ROWS), unread }
      }
      return {
        ...found,
        more: inArchive().catch((err) => {
          // Nobody waits for the answer to a query that was typed past.
          if (!signal.aborted)
            console.warn('[palette] could not search the archive', err)
          return {
            entries: [],
            unread: 0,
            missed: 'Couldn’t search the archive.',
          }
        }),
      }
    },
    [live, openChat, openConversationInPanel],
  )

  const recentFolders = useRecentFolderPaths()
  const now = useRelativeClock(open ? 0 : null)
  const addsAgents = capabilities.agentRegistry
  const localEntries = useMemo((): PaletteEntry[] => {
    if (!open) return NO_ENTRIES
    const platform = shortcutPlatform()
    const beside = placeBeside(active, projects, recentFolders, hasProjects)
    const pages: PaletteEntry[] = screenOptions.map((option) => {
      const goTo = PAGE_ACTIONS[option.value]
      const definition = goTo ? keybinding(goTo) : undefined
      return {
        id: `page:${option.value}`,
        kind: 'page',
        title: capitalised(option.label),
        detail: option.description,
        // A worker's page names its worker, so four pages from one worker
        // read as a set and a page is findable by the worker you remember.
        meta: option.source,
        metaMono: option.source !== undefined,
        keywords: [
          ...(option.keywords ?? []),
          ...(definition
            ? [definition.title, ...(definition.keywords ?? [])]
            : []),
        ],
        icon: option.icon,
        shortcut: goTo ? bindingsFor(goTo, platform)[0] : undefined,
        run: () => openScreen(option.value),
      }
    })

    // A side chat opens from its conversation's side panel and a sub-agent
    // from its chat, not from here.
    const chats: PaletteEntry[] = hideSideChats(listed)
      .filter((chat) => !chat.draft && !chat.spawnedBy)
      .slice(0, 40)
      .map((conversation) => ({
        id: `chat:${conversation.id}`,
        kind: 'chat',
        title: conversation.title || 'untitled chat',
        // The sidebar's own tag: two chats can share a title, not an age.
        meta: formatRelative(conversation.updatedAt, now),
        run: () => openChat(conversation.id),
      }))

    const digit = bindingsFor('workspace.selectByIndex', platform)[0]
    const workspaces: PaletteEntry[] = workspace.tabs.map((tab, index) => {
      const panels = tabColumns(tab)
      const current = tab.id === workspace.activeTabId
      return {
        id: `workspace:${tab.id}`,
        kind: 'workspace',
        title: tabLabel(tab, extPageTitles),
        detail: `${current ? 'Current · ' : ''}${panels} ${panels === 1 ? 'panel' : 'panels'}`,
        keywords: ['workspace', 'tab', 'switch'],
        shortcut: digit && index < 9 ? String(index + 1) : undefined,
        run: () => workspace.activate(tab.id),
      }
    })

    const workspaceRun: Record<WorkspaceActionId, () => void> = {
      'workspace.create': workspace.create,
      'panel.split': () => workspace.split('right'),
      'panel.splitLeft': () => workspace.split('left'),
      'panel.next': () => workspace.focusPane(1),
      'panel.previous': () => workspace.focusPane(-1),
      'panel.full': workspace.toggleFullPane,
      'workspace.next': () => workspace.step(1),
      'workspace.previous': () => workspace.step(-1),
      'workspace.close': () => workspace.close(workspace.activeTabId),
    }
    const several = workspace.tabs.length > 1
    const panes = tabColumns(
      workspace.tabs.find((tab) => tab.id === workspace.activeTabId) ??
        workspace.tabs[0],
    )
    const offered = (id: WorkspaceActionId): boolean => {
      if (id === 'workspace.create') return workspace.canCreate
      if (id === 'panel.split' || id === 'panel.splitLeft') return true
      if (id === 'panel.next' || id === 'panel.previous' || id === 'panel.full')
        return panes > 1
      return several
    }
    const workspaceActions: PaletteEntry[] = WORKSPACE_ACTIONS.filter(
      ({ id }) => offered(id),
    ).map(({ id, detail, icon }): PaletteEntry => {
      const definition = keybinding(id)
      return {
        id: `action:${id}`,
        kind: 'action',
        title: definition.title,
        detail,
        keywords: [...(definition.keywords ?? [])],
        shortcut: bindingsFor(id, platform)[0],
        icon,
        run: workspaceRun[id],
      }
    })

    // A worker-level command lives exactly as long as its worker's script
    // (the loader tears it down with the rest), so it is listed whether or
    // not that worker registers a page under the id — a worker whose UI is
    // an overlay has none.
    const pageCommandRows: PaletteEntry[] = []
    for (const entry of offeredPageCommands(pageCommands)) {
      const page = extPages.find((candidate) => candidate.id === entry.pageId)
      const pageTitle = capitalised(
        entry.pageTitle ?? page?.title ?? entry.pageId,
      )
      pageCommandRows.push({
        id: `command:${entry.key}`,
        kind: 'command',
        title: entry.command.title,
        detail: entry.command.detail,
        meta: pageTitle,
        keywords: [...(entry.command.keywords ?? []), entry.pageId, pageTitle],
        shortcut: entry.bindings[0],
        run: entry.command.run,
      })
    }

    // Providers: each installed one opens its settings; each the registry
    // offers that is not installed opens the Providers dialog searched for it,
    // where its Add provider action is.
    const providerMedia = (id: string, label: string, iconSvg?: string) => (
      <ProviderIcon iconSvg={iconSvg} label={label} providerId={id} />
    )
    const installedProviderRows: PaletteEntry[] = presentProviders.map(
      (provider) => {
        const label =
          provider.display_name ??
          formatProviderLabel(provider.id) ??
          provider.id
        return {
          id: `action:provider:${provider.id}`,
          kind: 'action',
          title: `Configure ${label}`,
          detail: 'Provider credentials and settings',
          meta: 'Provider',
          keywords: [provider.id, label, 'provider', 'api key', 'models'],
          media: providerMedia(provider.id, label, provider.icon_svg),
          run: () =>
            requestModelLibrary({ view: 'provider', providerId: provider.id }),
        }
      },
    )
    const addProviderRows: PaletteEntry[] = (registryProviders ?? [])
      .filter(
        (worker) =>
          !presentProviders.some((provider) =>
            registryWorkerMatchesProvider(worker.name, provider.id),
          ),
      )
      .map((worker) => {
        const id = providerIdForRegistryWorker(worker.name)
        const label = formatProviderLabel(id) ?? worker.name
        return {
          id: `action:add-provider:${worker.name}`,
          kind: 'action',
          title: `Add ${label}`,
          detail: 'Provider not installed',
          meta: 'Provider',
          keywords: [worker.name, id, label, 'provider', 'install'],
          media: providerMedia(id, label),
          run: () =>
            requestModelLibrary({
              view: 'library',
              query: label,
              registryWorkers: registryProviders ?? undefined,
            }),
        }
      })

    const actions: PaletteEntry[] = [
      ...workspaceActions,
      {
        id: 'action:new-chat',
        kind: 'action',
        title: 'New chat',
        detail: 'Start a chat',
        keywords: ['conversation', 'session'],
        shortcut: bindingsFor('chat.new', platform)[0],
        icon: SquarePen,
        run: () => {
          if (chatWindow) {
            void chatWindow.goTo({ kind: 'dialog', dialog: 'new-chat' })
            return
          }
          openScreen('chat')
          requestChatDialog('new-chat')
        },
      },
      // Greyed-out rows don't exist here: an unsent chat has none.
      ...(windowEntry && !windowEntry.disabled
        ? [
            {
              id: 'action:chat-window',
              kind: 'action',
              title: windowEntry.label,
              detail: activeTitle,
              keywords: ['pop out', 'detach', 'new window', 'main window'],
              icon: AppWindow,
              run: windowEntry.run,
            } satisfies PaletteEntry,
          ]
        : []),
      ...(active && !active.draft
        ? [
            {
              id: 'action:copy-chat-link',
              kind: 'action' as const,
              title: 'Copy link to this chat',
              detail: active.title || 'untitled chat',
              keywords: ['address', 'url', 'share'],
              icon: Link,
              run: () => void copyTextToClipboard(chatLink(active.id)),
            },
          ]
        : []),
      ...(['chat.next', 'chat.previous'] as const).map((id): PaletteEntry => {
        const definition = keybinding(id)
        const step = id === 'chat.next' ? 1 : -1
        return {
          id: `action:${id}`,
          kind: 'action',
          title: definition.title,
          detail:
            step === 1
              ? 'The one below in the chat list'
              : 'The one above in the chat list',
          keywords: [...(definition.keywords ?? [])],
          shortcut: bindingsFor(id, platform)[0],
          icon: step === 1 ? ArrowDown : ArrowUp,
          run: () => onMoveToChat({ step }),
        }
      }),
      ...(beside
        ? [
            {
              id: 'action:new-chat-here',
              kind: 'action',
              title: `New chat in ${beside.name}`,
              detail: 'The project of the chat that is open',
              keywords: [...(keybinding('chat.newLocal').keywords ?? [])],
              shortcut: bindingsFor('chat.newLocal', platform)[0],
              icon: SquarePen,
              // By its folder: the pane that opens may show another chat.
              run: () => {
                openScreen('chat')
                requestProjectChat({ folder: beside.folder })
              },
            } satisfies PaletteEntry,
          ]
        : []),
      {
        id: 'action:new-chat-without-project',
        kind: 'action',
        title: 'New chat without a project',
        keywords: [...(keybinding('chat.newWithoutProject').keywords ?? [])],
        shortcut: bindingsFor('chat.newWithoutProject', platform)[0],
        icon: SquarePen,
        run: () => {
          // The palette gives the focus back before the chat asks for it.
          flushSync(() => {})
          openScreen('chat')
          requestChatDialog('new-chat-without-project')
        },
      },
      ...(live && onPageChange
        ? [
            {
              id: 'action:add-project',
              kind: 'action',
              title: 'Add project',
              detail: 'Open a folder or clone a repository',
              keywords: [...(keybinding('project.add').keywords ?? [])],
              shortcut: bindingsFor('project.add', platform)[0],
              icon: FolderPlus,
              keepOpen: true,
              run: () => onPageChange({ page: 'add-project' }),
            } satisfies PaletteEntry,
            ...projectSourceEntries(
              listProjectSources({ capabilities }),
              (source) => onPageChange({ page: 'add-project', source }),
            ),
          ]
        : []),
      {
        id: 'action:settings',
        kind: 'action',
        title: 'Open settings',
        detail: 'ADE and worker settings',
        keywords: ['settings', 'configuration', 'preferences', 'options'],
        shortcut: bindingsFor('app.settings', platform)[0],
        icon: Settings,
        run: onOpenSettings,
      },
      {
        id: 'action:setup',
        kind: 'action',
        title: 'Set up models and keys',
        detail:
          'Connect a provider, store API keys and set up a decision model',
        keywords: [...SETUP_WIZARD_KEYWORDS],
        icon: Sparkles,
        run: () => requestOnboardingWizard(),
      },
      ...(chromiumMissing
        ? [
            {
              id: 'action:install-chromium',
              kind: 'action',
              title: 'Install Chromium',
              detail: 'Lets agents open and check the pages they build',
              keywords: [
                'browser',
                'chromium',
                'chrome',
                'download',
                'install',
                'setup',
              ],
              icon: Download,
              run: () => requestOnboardingWizard('browser'),
            } satisfies PaletteEntry,
          ]
        : []),
      {
        id: 'action:models',
        kind: 'action',
        title: 'Model providers',
        detail: 'Set up who serves the models',
        keywords: ['models', 'provider', 'key', 'llm'],
        icon: LayoutGrid,
        run: () => requestModelLibrary(),
      },
      {
        id: 'action:add-provider',
        kind: 'action',
        title: addDialogTitle(addsAgents),
        detail: addsAgents
          ? 'Such as OpenCode, or who serves the models'
          : 'Install a provider worker from the registry',
        keywords: [
          'provider',
          'install',
          'registry',
          'llm',
          'models',
          ...(addsAgents ? ['agent', 'harness'] : []),
        ],
        icon: Plus,
        run: () => requestModelLibrary({ view: 'add-provider' }),
      },
      ...installedProviderRows,
      ...addProviderRows,
      {
        id: 'action:shortcuts',
        kind: 'action',
        title: 'Show keyboard shortcuts',
        detail: 'Every shortcut in the ADE',
        keywords: ['keys', 'help', 'shortcut', 'reference'],
        shortcut: bindingsFor('app.shortcuts', platform)[0],
        icon: Keyboard,
        run: onOpenShortcuts,
      },
      {
        id: 'action:broadcast',
        kind: 'action',
        title: broadcasting
          ? 'Turn off broadcast mode'
          : 'Turn on broadcast mode',
        detail: 'Hide personal details on a stream or a shared screen',
        keywords: ['stream', 'share screen', 'privacy', 'hide', 'blur'],
        shortcut: bindingsFor('app.broadcast', platform)[0],
        icon: broadcasting ? Eye : EyeOff,
        run: () => setBroadcasting(!broadcasting),
      },
      {
        id: 'action:theme',
        kind: 'action',
        // Named for the intent ("change theme"); the detail says which way.
        title: 'Change theme',
        detail:
          theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme',
        keywords: ['dark', 'light', 'appearance', 'mode', 'color'],
        icon: theme === 'dark' ? Sun : Moon,
        run: () => onThemeChange(theme === 'dark' ? 'light' : 'dark'),
      },
    ]

    const actionTitles = new Set(
      actions.map((action) => action.title.toLowerCase()),
    )
    const isNew = (row: PaletteEntry) =>
      !actionTitles.has(row.title.toLowerCase())
    const commands = pageCommandRows.filter(isNew)

    const inProjects = projectEntries(projects, recentFolders, (folder) => {
      openScreen('chat')
      requestProjectChat({ folder })
    })
    return [
      ...actions,
      ...commands,
      ...workspaces,
      ...pages,
      ...chats,
      ...inProjects,
      ...settingEntries(settingFields).filter(isNew),
    ]
  }, [
    addsAgents,
    screenOptions,
    extPageTitles,
    workspace,
    pageCommands,
    extPages,
    open,
    listed,
    active,
    openChat,
    chatWindow,
    windowEntry,
    activeTitle,
    openScreen,
    onOpenSettings,
    onOpenShortcuts,
    onMoveToChat,
    theme,
    onThemeChange,
    broadcasting,
    chromiumMissing,
    presentProviders,
    registryProviders,
    settingFields,
    live,
    onPageChange,
    projects,
    capabilities,
    hasProjects,
    bindingsFor,
    now,
    recentFolders,
  ])
  const closePalette = useCallback(() => {
    question?.dismiss()
    onOpenChange(false)
    onPageChange?.(null)
  }, [question, onOpenChange, onPageChange])
  const addProject = useAddProjectHost({
    live,
    chatId: page?.chatId,
    screenOptions,
    openScreen,
    openChat,
    openWorker: openWorkerToSetUp,
    onClose: closePalette,
    // The pane that asked may be gone by now: then back to the search.
    onExit: () => {
      if (!page?.onBack?.()) onPageChange?.(null)
    },
  })

  return (
    <>
      <ModelLibraryHost />
      <ProjectCloneToastCoordinator
        enabled={live}
        onOpenProject={addProject.openExistingProject}
      />
      <KeptPalette
        open={open}
        onClose={closePalette}
        page={
          question
            ? newChatPage(question)
            : open && page
              ? {
                  label: 'Add project',
                  content: (
                    <AddProjectPage
                      // Another source is another beginning, and one asked for
                      // before the engine's functions are known begins again.
                      key={`${page.source ?? ''}/${!page.source || addProject.host.capabilities.loaded}`}
                      ref={addProjectPage}
                      source={page.source}
                      {...addProject.host}
                    />
                  ),
                  onEscape: () => addProjectPage.current?.back(),
                }
              : null
        }
        registryNotice={
          live &&
          (registry.manualReason || registry.error || registry.searching) ? (
            <RegistrySearch
              reason={registry.manualReason}
              searchOnce={registry.searchOnce}
              failed={registry.error}
              searching={registry.searching}
              disabled={registry.searching}
            />
          ) : null
        }
        localEntries={localEntries}
        onOpenWorker={openWorker}
        onOpenFunction={openFunction}
        sources={sources}
        workingDir={active?.workingDir ?? null}
        conversationId={active?.id ?? null}
        initialQuery={initialQuery}
        liveSearch={liveSearch}
      />
    </>
  )
}
