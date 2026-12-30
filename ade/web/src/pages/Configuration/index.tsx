import {
  BookOpen,
  Bot,
  Box,
  Braces,
  Brain,
  BrainCircuit,
  Cable,
  Clock3,
  Code2,
  Database,
  FilePenLine,
  FileText,
  FolderTree,
  GitBranch,
  Globe2,
  HardDrive,
  KeyRound,
  LayoutTemplate,
  ListTodo,
  type LucideIcon,
  Mail,
  MessagesSquare,
  Mic,
  Monitor,
  Network,
  Palette,
  Radio,
  Route,
  ScanSearch,
  Send,
  Settings2,
  ShieldCheck,
  Sparkles,
  SquareTerminal,
  Webhook,
  Workflow,
} from '@iii-workers/icons'
import { MotionConfig } from 'motion/react'
import { useCallback, useEffect, useMemo, useSyncExternalStore } from 'react'
import { SwitchSizeProvider } from '@/components/shadcn/switch'
import { Skeleton } from '@/components/ui/Skeleton'
import { useContainerNarrow } from '@/hooks/use-container-narrow'
import {
  hashForWorkersConfiguration,
  replaceHash,
  useWorkersConfigurationRoute,
} from '@/hooks/use-hash-route'
import { useSkipPermissions } from '@/hooks/use-skip-permissions'
import type { ThemePreference } from '@/hooks/use-theme'
import { getDefaultBackend } from '@/lib/backend'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import {
  configurationFormFamily,
  resolveConfigurationFamily,
} from '@/lib/configuration-family'
import { useConversationsCtxOptional } from '@/lib/conversations-context'
import { NEUTRAL_SURFACE } from '@/lib/neutral-surface'
import {
  useExtConfigForms,
  useUiAssetsStatus,
  useWorkerPagesOff,
  WORKER_PAGES_OFF,
} from '@/lib/ui-slots'
import { cn } from '@/lib/utils'
import { SettingsPageTransition } from './components/motion'
import { SettingsPageHeader } from './components/primitives'
import {
  type SettingsNavEntry,
  type SettingsNavGroupView,
  SettingsNavigation,
} from './components/SettingsNavigation'
import {
  SettingsCloseContext,
  SettingsPageContext,
} from './components/settings-frame'
import { isOperatorConfiguration } from './lib/configuration-catalog'
import { generalSearchFields } from './lib/general-settings-index'
import { revealGeneralRow } from './lib/reveal-general-row'
import {
  hashForSettingsPage,
  SETTINGS_NAV_GROUPS,
  SETTINGS_PAGE_LABELS,
  type SettingsPageId,
  settingsPageFromHash,
  settingsPageOfField,
} from './lib/settings-pages'
import {
  buildSettingsSearchIndex,
  type SettingsSearchDoc,
  type SettingsSearchField,
  schemaSearchFields,
  sharedIdPrefixes,
  stripIdPrefix,
} from './lib/settings-search'
import { ConsoleSettingsTab } from './tabs/ConsoleSettingsTab'
import { WorkersPage } from './tabs/WorkersPage'
import type { ConfigurationSchemaView } from './tabs/WorkersTab/api'
import { EditorEmptyState } from './tabs/WorkersTab/EmptyState'
import {
  useConfigurationsList,
  useWorkerRegistryReactivity,
} from './tabs/WorkersTab/hooks'
import { WorkerEditor } from './tabs/WorkersTab/WorkerEditor'

const NARROW_BELOW = 720

const PAGE_ICONS: Record<SettingsPageId, LucideIcon> = {
  general: Settings2,
  appearance: Palette,
  chat: MessagesSquare,
  harnesses: Bot,
  permissions: ShieldCheck,
  projects: FolderTree,
  workers: Box,
}

/** Where the topic says more than the worker's own icon. */
const TOPIC_ICONS: Record<string, LucideIcon> = {
  Voice: Mic,
  Skills: BookOpen,
}

const pageDocId = (page: SettingsPageId) => `page:${page}`

const settingsPageNow = () =>
  settingsPageFromHash(
    typeof window === 'undefined' ? '' : window.location.hash,
  )

/** The open page of the ADE's own settings, from the address. */
function useSettingsPage(): SettingsPageId {
  return useSyncExternalStore(
    (onChange) => {
      window.addEventListener('hashchange', onChange)
      return () => window.removeEventListener('hashchange', onChange)
    },
    settingsPageNow,
    settingsPageNow,
  )
}

const CONFIGURATION_ICONS: Record<string, LucideIcon> = {
  a2ui: LayoutTemplate,
  'approval-gate': ShieldCheck,
  bridge: Cable,
  browser: Globe2,
  canvas: Palette,
  'claude-code': Bot,
  'code-runner': Code2,
  codex: Bot,
  computer: Monitor,
  console: Settings2,
  'context-manager': BrainCircuit,
  cron: Clock3,
  cursor: Bot,
  database: Database,
  devin: Bot,
  document: FileText,
  editor: FilePenLine,
  email: Mail,
  fp: Workflow,
  github: GitBranch,
  grok: Bot,
  harness: Network,
  http: Webhook,
  ide: SquareTerminal,
  'iii-directory': FolderTree,
  'llm-router': Route,
  memory: Brain,
  'memory-consolidate': BrainCircuit,
  opencode: Bot,
  openwiki: BookOpen,
  pdf: FileText,
  pi: Bot,
  'provider-xai': Sparkles,
  pubsub: Radio,
  queue: ListTodo,
  'rbac-proxy': KeyRound,
  'sandbox-code-runner': Code2,
  'security-scan': ScanSearch,
  'session-manager': MessagesSquare,
  shell: SquareTerminal,
  slack: MessagesSquare,
  state: Braces,
  storage: HardDrive,
  tailscale: Network,
  'telegram-bot': Send,
  vscode: Code2,
  web: Globe2,
  workflow: Workflow,
  worktree: GitBranch,
}

/** Stable operator-facing names. Registration metadata remains useful for the
 * description, but several workers historically reused generic names such as
 * "Console"; the settings catalog should never present indistinguishable
 * navigation rows. */
const CONFIGURATION_NAMES: Record<string, string> = {
  a2ui: 'A2UI',
  'approval-gate': 'Approval Gate',
  bridge: 'Bridge',
  browser: 'Browser',
  canvas: 'Canvas',
  'claude-code': 'Claude Code',
  'code-runner': 'Code Runner',
  codex: 'Codex',
  computer: 'Computer',
  console: 'ADE',
  'context-manager': 'Context Manager',
  cron: 'Cron',
  cursor: 'Cursor',
  database: 'Database',
  devin: 'Devin',
  document: 'Document',
  editor: 'Editor',
  email: 'Email',
  fp: 'FP',
  github: 'GitHub',
  grok: 'Grok',
  harness: 'Harness',
  http: 'HTTP',
  ide: 'IDE',
  'iii-directory': 'III Directory',
  'llm-router': 'LLM Router',
  memory: 'Memory',
  'memory-consolidate': 'Memory Consolidation',
  opencode: 'OpenCode',
  openwiki: 'OpenWiki',
  pdf: 'PDF',
  pi: 'Pi',
  'provider-xai': 'xAI Provider',
  pubsub: 'Pub/Sub',
  queue: 'Queue',
  'rbac-proxy': 'RBAC Proxy',
  'sandbox-code-runner': 'Sandbox Code Runner',
  'security-scan': 'Security Scan',
  'session-manager': 'Session Manager',
  shell: 'IDE',
  slack: 'Slack',
  state: 'State',
  storage: 'Storage',
  tailscale: 'Tailscale',
  'telegram-bot': 'Telegram Bot',
  vscode: 'VS Code',
  web: 'Web',
  workflow: 'Workflow',
  worktree: 'Worktree',
}

interface ConfigurationProps {
  /** Only the workspace can reveal another pane behind Settings. */
  hasWorkspace?: boolean
  theme: ThemePreference
  onThemeChange: (next: ThemePreference) => void
  onDirtyChange: (dirty: boolean) => void
  tryNavigate: (action: () => void) => boolean
  /** Close the hosting dialog; drawn in the content header (and the sidebar
   * when it is the whole dialog). */
  onClose?: () => void
}

/**
 * One settings workspace for console preferences and every registered worker.
 * Selection is URL-owned so global links and worker pane actions can land on a
 * precise form. The sidebar collapses to a drill-in menu when the dialog is
 * narrow; the route remains the source of truth in both layouts.
 */
export function Configuration({
  hasWorkspace,
  theme,
  onThemeChange,
  onDirtyChange,
  tryNavigate,
  onClose,
}: ConfigurationProps) {
  const [route, navigateWorker] = useWorkersConfigurationRoute()
  const configurationsQuery = useConfigurationsList()
  const configForms = useExtConfigForms()
  const uiAssetsStatus = useUiAssetsStatus()
  const pagesOff = useWorkerPagesOff()
  useWorkerRegistryReactivity()

  const configFormIds = useMemo(
    () => new Set(configForms.map((form) => form.configurationId)),
    [configForms],
  )
  // A form makes an entry editable. The configuration registry owns the list.
  const hasForm = useCallback(
    (entry: ConfigurationSchemaView) =>
      configFormIds.has(entry.id) ||
      configFormIds.has(configurationFormFamily(entry)),
    [configFormIds],
  )
  const entries = useMemo(
    () =>
      (configurationsQuery.data ?? [])
        .filter(isOperatorConfiguration)
        .sort((left, right) =>
          configurationName(left).localeCompare(configurationName(right)),
        ),
    [configurationsQuery.data],
  )
  const settingsLoading =
    configurationsQuery.isLoading || uiAssetsStatus === 'loading'
  // A worker page asks for its settings by form family (`voice`), but a
  // compose stack registers the entry under its own name (`hangzhou-voice`,
  // `metadata.ui_form: "voice"`). Resolve a family to the one live entry
  // that owns it, the way the pane header's settings action does; several
  // instances stay unresolved rather than editing an arbitrary one.
  // The family resolves against every live entry, not only those whose form
  // has loaded: a second instance still loading its form must keep the
  // family ambiguous instead of letting the first one win.
  const selectedId = useMemo(() => {
    const requested = route.configurationId
    if (!requested) return null
    if (entries.some((entry) => entry.id === requested)) return requested
    const resolution = resolveConfigurationFamily(requested, entries)
    return resolution.kind === 'resolved' ? resolution.id : null
  }, [route.configurationId, entries])
  const selectedEntry = selectedId
    ? (entries.find((entry) => entry.id === selectedId) ?? null)
    : null
  // Then name the entry in the URL, in place: the sidebar marks it, and Back
  // never lands on the family link only to be sent forward again.
  // Only from a settled list: cached data shown during a refetch could name
  // one instance before the fresh list reveals a second, and once the hash
  // holds an instance id the family route cannot come back.
  const listSettled =
    !configurationsQuery.isFetching && uiAssetsStatus !== 'loading'
  useEffect(() => {
    if (!listSettled) return
    if (!selectedId || selectedId === route.configurationId) return
    replaceHash(hashForWorkersConfiguration(selectedId, route.fieldPath))
    navigateWorker(selectedId, route.fieldPath)
  }, [
    listSettled,
    selectedId,
    route.configurationId,
    route.fieldPath,
    navigateWorker,
  ])
  const [rootRef, narrow] = useContainerNarrow(NARROW_BELOW)

  const addressPage = useSettingsPage()
  // An old link to the bare workers route names no worker: the whole list.
  const page: SettingsPageId =
    route.open && route.configurationId === null ? 'workers' : addressPage
  const workerMenuOpen = route.open && route.configurationId === null
  const showNavigation = !narrow || workerMenuOpen
  const showContent = !narrow || !workerMenuOpen

  const selectPage = (next: SettingsPageId) => {
    if (!route.open && next === page) return
    tryNavigate(() => {
      window.location.hash = hashForSettingsPage(next)
    })
  }
  const selectWorker = (configurationId: string) => {
    if (configurationId === route.configurationId) return
    tryNavigate(() => navigateWorker(configurationId))
  }
  const showMobileNavigation = () => {
    tryNavigate(() => navigateWorker(null))
  }

  // Workers with an entry of their own in the sidebar, under its name. A
  // family with several instances has none: they are all on Workers.
  const topics = useMemo(() => {
    const labels = new Map<string, string>()
    for (const { targets } of SETTINGS_NAV_GROUPS)
      for (const target of targets) {
        if (target.kind !== 'worker') continue
        const found = resolveConfigurationFamily(target.family, entries)
        if (found.kind === 'resolved') labels.set(found.id, target.label)
      }
    return labels
  }, [entries])
  const navEntries = useMemo<SettingsNavEntry[]>(() => {
    // People type keys into these forms. Where a name on screen could mean
    // two things, the technical name says which worker it is.
    const same = (name: string) => name.trim().toLowerCase()
    const shown = new Map<string, number>(
      Object.values(SETTINGS_PAGE_LABELS).map((label) => [same(label), 1]),
    )
    const labelled = entries.map((entry) => {
      const label = topics.get(entry.id) ?? configurationName(entry)
      shown.set(same(label), (shown.get(same(label)) ?? 0) + 1)
      return { entry, label }
    })
    return labelled.map(({ entry, label }) => ({
      id: entry.id,
      label,
      description: entry.description ?? '',
      icon: iconForConfiguration(entry),
      ...((shown.get(same(label)) ?? 0) > 1 ? { technicalName: entry.id } : {}),
    }))
  }, [entries, topics])
  const selectedNav = navEntries.find((entry) => entry.id === selectedId)

  // Only index fields when a form can open them. General includes
  // Permissions only while the approval-gate worker is connected
  // (outside the provider, as in Storybook, it counts as connected).
  const conversations = useConversationsCtxOptional()
  const approvalGateAvailable = conversations
    ? conversations.approvalGateAvailable
    : true
  // Chat › Projects and Session descriptions render on engines that have them.
  const chatCaps = useChatCapabilities(getDefaultBackend().id === 'real')
  const skipPermissions = useSkipPermissions(
    getDefaultBackend().id === 'real',
  ).visible
  const chatSearch = useMemo(
    () => ({
      projects: chatCaps.projects,
      descriptions: chatCaps.chatSettings && chatCaps.setDescription,
      claudeAccounts: chatCaps.harnessRetry,
      skipPermissions,
      autocompact: chatCaps.autocompact && chatCaps.chatSettings,
      harnesses: chatCaps.harnesses,
    }),
    [
      chatCaps.projects,
      chatCaps.chatSettings,
      chatCaps.setDescription,
      chatCaps.harnessRetry,
      skipPermissions,
      chatCaps.autocompact,
      chatCaps.harnesses,
    ],
  )
  // A page this engine has nothing for has no entry.
  const hiddenPages = useMemo(() => {
    const hidden = new Set<SettingsPageId>()
    if (!chatSearch.projects) hidden.add('projects')
    if (
      !chatSearch.harnesses &&
      !chatSearch.claudeAccounts &&
      !chatSearch.skipPermissions
    )
      hidden.add('harnesses')
    return hidden
  }, [chatSearch])
  const groups: SettingsNavGroupView[] = SETTINGS_NAV_GROUPS.map((group) => ({
    heading: group.heading,
    headingHidden: group.headingHidden,
    items: group.targets.flatMap((target) => {
      if (target.kind === 'worker')
        return navEntries
          .filter((entry) => topics.get(entry.id) === target.label)
          .map(({ id, label, icon }) => ({
            key: id,
            label,
            icon: TOPIC_ICONS[label] ?? icon,
            onSelect: () => selectWorker(id),
          }))
      const { page: id } = target
      if (hiddenPages.has(id) && id !== page) return []
      return [
        {
          key: pageDocId(id),
          label: SETTINGS_PAGE_LABELS[id],
          icon: PAGE_ICONS[id],
          onSelect: () => selectPage(id),
        },
      ]
    }),
  })).filter((group) => group.items.length > 0)
  const workersOpen = page === 'workers' && route.configurationId === null
  // On a phone the menu is a page of its own: nothing is open beside it.
  const selectedKey =
    narrow && workerMenuOpen
      ? null
      : selectedId && topics.has(selectedId)
        ? selectedId
        : pageDocId(route.configurationId ? 'workers' : page)
  const otherWorkers = navEntries.filter((entry) => !topics.has(entry.id))

  const searchIndex = useMemo(() => {
    const prefixes = sharedIdPrefixes(entries.map((entry) => entry.id))
    const docs: SettingsSearchDoc[] = [
      ...(Object.keys(SETTINGS_PAGE_LABELS) as SettingsPageId[])
        .filter((id) => !hiddenPages.has(id))
        .map((id) => ({
          id: pageDocId(id),
          name: SETTINGS_PAGE_LABELS[id],
          aliases: id === 'general' ? ['preferences'] : [],
          description: '',
          fields: generalSearchFields(approvalGateAvailable, chatSearch).filter(
            (field) => settingsPageOfField(field) === id,
          ),
        })),
      ...entries.map((entry) => ({
        id: entry.id,
        name: topics.get(entry.id) ?? configurationName(entry),
        aliases: [
          configurationName(entry),
          configurationFormFamily(entry),
          stripIdPrefix(entry.id, prefixes),
        ],
        description: entry.description,
        fields: hasForm(entry) ? schemaSearchFields(entry.schema) : [],
      })),
    ]
    return buildSettingsSearchIndex(docs)
  }, [entries, hasForm, approvalGateAvailable, chatSearch, hiddenPages, topics])

  const selectSearchResult = useCallback(
    (docId: string, field?: SettingsSearchField) => {
      if (docId.startsWith('page:')) {
        const next = docId.slice('page:'.length) as SettingsPageId
        const anchors = [field?.anchor, field?.fallbackAnchor].filter(
          (anchor): anchor is string => Boolean(anchor),
        )
        if (!route.open && next === page) {
          revealGeneralRow(anchors)
          return
        }
        tryNavigate(() => {
          window.location.hash = hashForSettingsPage(next)
          revealGeneralRow(anchors)
        })
        return
      }
      const path = field?.path ?? []
      // The same editor stays mounted: only the linked field changes, so
      // there is no draft to guard.
      if (docId === route.configurationId) {
        navigateWorker(docId, path)
        return
      }
      tryNavigate(() => navigateWorker(docId, path))
    },
    [route.open, route.configurationId, page, tryNavigate, navigateWorker],
  )

  const paneKey = workersOpen
    ? 'workers'
    : !route.open
      ? page
      : settingsLoading
        ? 'loading'
        : configurationsQuery.isError
          ? 'error'
          : (route.configurationId ?? 'none')

  return (
    <MotionConfig reducedMotion="user">
      <SettingsCloseContext value={onClose}>
        <SettingsPageContext value={page}>
          <SwitchSizeProvider value="sm">
            <div
              ref={rootRef}
              className={cn(
                NEUTRAL_SURFACE,
                'configuration-surface flex min-h-0 min-w-0 flex-1 bg-background font-inter text-sm text-foreground antialiased',
                // A neutral focus stroke: the console's light accent ring is burnt
                // orange, which the neutral settings page has no other use for.
              )}
            >
              {showNavigation ? (
                <SettingsNavigation
                  entries={navEntries}
                  groups={groups}
                  selectedKey={selectedKey}
                  searchIndex={searchIndex}
                  onSelectResult={selectSearchResult}
                  isLoading={settingsLoading}
                  isError={configurationsQuery.isError}
                  errorMessage={
                    (configurationsQuery.error as Error | null)?.message
                  }
                  narrow={narrow}
                  onClose={onClose}
                />
              ) : null}

              {showContent ? (
                <main
                  // The dialog parks its initial focus here, so opening settings
                  // paints no focus ring; Tab moves on to the first control.
                  data-settings-focus-root
                  tabIndex={-1}
                  className="@container flex min-h-0 min-w-0 flex-1 flex-col outline-none"
                  aria-label={
                    route.configurationId
                      ? `${selectedNav?.label ?? 'Worker'} settings`
                      : `${SETTINGS_PAGE_LABELS[page]} settings`
                  }
                >
                  <SettingsPageTransition pageKey={paneKey}>
                    {workersOpen ? (
                      <WorkersPage
                        entries={otherWorkers}
                        isLoading={configurationsQuery.isLoading}
                        errorMessage={
                          (configurationsQuery.error as Error | null)?.message
                        }
                        onOpen={selectWorker}
                        onBack={narrow ? showMobileNavigation : undefined}
                      />
                    ) : !route.open ? (
                      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto overscroll-contain">
                        <SettingsPageHeader
                          title={SETTINGS_PAGE_LABELS[page]}
                          onBack={narrow ? showMobileNavigation : undefined}
                        />
                        <ConsoleSettingsTab
                          theme={theme}
                          onThemeChange={onThemeChange}
                          onClose={onClose}
                        />
                        {!hiddenPages.has(page) ? null : chatCaps.loaded ||
                          getDefaultBackend().id !== 'real' ? (
                          <EditorEmptyState
                            title="Nothing to set here"
                            description="This engine doesn't offer it."
                          />
                        ) : (
                          <LoadingRows />
                        )}
                      </div>
                    ) : settingsLoading ? (
                      <ConfigurationLoading
                        title={selectedNav?.label ?? 'Workers'}
                        onBack={narrow ? showMobileNavigation : undefined}
                      />
                    ) : configurationsQuery.isError ? (
                      <ConfigurationUnavailable
                        onBack={narrow ? showMobileNavigation : undefined}
                        headerTitle="Worker settings"
                        title="Could not load worker settings"
                        description={
                          (configurationsQuery.error as Error | null)
                            ?.message ??
                          'The configuration worker did not return the registered workers.'
                        }
                      />
                    ) : selectedEntry && !hasForm(selectedEntry) ? (
                      <ConfigurationUnavailable
                        onBack={narrow ? showMobileNavigation : undefined}
                        headerTitle={selectedNav?.label ?? 'Worker'}
                        headerTechnicalName={selectedNav?.technicalName}
                        headerDescription={selectedEntry.description}
                        title={
                          uiAssetsStatus === 'unavailable'
                            ? 'Worker interfaces unavailable'
                            : pagesOff
                              ? WORKER_PAGES_OFF.title
                              : 'No settings form'
                        }
                        description={
                          uiAssetsStatus === 'unavailable'
                            ? 'Check that worker interfaces are enabled in the ADE, then reload the page.'
                            : pagesOff
                              ? WORKER_PAGES_OFF.description
                              : 'This configuration is registered, but no form is available to edit it in Settings.'
                        }
                      />
                    ) : selectedEntry ? (
                      <WorkerEditor
                        key={selectedEntry.id}
                        entry={selectedEntry}
                        title={selectedNav?.label}
                        technicalName={selectedNav?.technicalName}
                        parent={
                          topics.has(selectedEntry.id)
                            ? undefined
                            : {
                                label: 'Workers',
                                onOpen: () => selectPage('workers'),
                              }
                        }
                        onDirtyChange={onDirtyChange}
                        requestCloseSettings={
                          hasWorkspace ? onClose : undefined
                        }
                        onBack={narrow ? showMobileNavigation : undefined}
                      />
                    ) : route.configurationId ? (
                      <ConfigurationUnavailable
                        onBack={narrow ? showMobileNavigation : undefined}
                        headerTitle={configurationName({
                          id: route.configurationId,
                          name: route.configurationId,
                        })}
                        title="Worker settings unavailable"
                        description={`No configurable worker named “${route.configurationId}” is available. Start or enable its worker, then try again.`}
                      />
                    ) : null}
                  </SettingsPageTransition>
                </main>
              ) : null}
            </div>
          </SwitchSizeProvider>
        </SettingsPageContext>
      </SettingsCloseContext>
    </MotionConfig>
  )
}

function LoadingRows() {
  return (
    <div className="mx-auto flex w-full max-w-4xl flex-col gap-4 px-5 pt-6 @3xl:px-6">
      <Skeleton className="h-5 w-40" />
      <Skeleton className="h-9 w-full" />
      <Skeleton className="h-9 w-full" />
    </div>
  )
}

function ConfigurationLoading({
  title,
  onBack,
}: {
  title: string
  onBack?: () => void
}) {
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto overscroll-contain">
      <SettingsPageHeader
        title={title}
        description="Loading the registered configuration."
        onBack={onBack}
      />
      <LoadingRows />
    </div>
  )
}

function ConfigurationUnavailable({
  headerTitle,
  headerTechnicalName,
  headerDescription = 'Configuration is temporarily unavailable.',
  title,
  description,
  onBack,
}: {
  headerTitle: string
  headerTechnicalName?: string
  headerDescription?: string
  title: string
  description: string
  onBack?: () => void
}) {
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto overscroll-contain">
      <SettingsPageHeader
        title={headerTitle}
        technicalName={headerTechnicalName}
        description={headerDescription}
        onBack={onBack}
      />
      <EditorEmptyState title={title} description={description} />
    </div>
  )
}

function iconForConfiguration(
  entry: Pick<ConfigurationSchemaView, 'id' | 'metadata'>,
): LucideIcon {
  return CONFIGURATION_ICONS[configurationFormFamily(entry)] ?? Box
}

/** The name people read, in the menu, the title and search: never the id. */
function configurationName(
  entry: Pick<ConfigurationSchemaView, 'id' | 'name' | 'metadata'>,
): string {
  const stableName = CONFIGURATION_NAMES[configurationFormFamily(entry)]
  if (stableName) return stableName
  if (entry.name && entry.name !== entry.id) return entry.name
  const words = entry.id.replace(/[-_]+/g, ' ').trim()
  return words ? words[0].toUpperCase() + words.slice(1) : entry.id
}
