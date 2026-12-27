import {
  Bookmark,
  Bot,
  Brain,
  Command,
  Paperclip,
  Shield,
  SlidersHorizontal,
  Sparkles,
} from '@iii-workers/icons'
import {
  type ReactNode,
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { FullModeConfirmContent } from '@/components/permissions/FullModeConfirmDialog'
import { PERMISSION_MODE_ICONS } from '@/components/permissions/PermissionButton'
import { PermissionModePickerPanel } from '@/components/permissions/PermissionModePicker'
import {
  openPermissionNote,
  PermissionNoteIcon,
} from '@/components/permissions/PermissionNotePill'
import { FolderGlyph } from '@/components/projects/ProjectDot'
import { BottomSheet, BottomSheetContent } from '@/components/ui/BottomSheet'
import {
  SheetDensityContext,
  SheetMenuGroup,
  SheetMenuRow,
  SheetPage,
  useSheetNavigation,
} from '@/components/ui/SheetNavigation'
import { useModelAccounts } from '@/hooks/use-provider-accounts-value'
import type { PermissionMode } from '@/lib/backend/approval-settings'
import type { PermissionNote } from '@/lib/chat-permissions'
import { useConversationsCtxOptional } from '@/lib/conversations-context'
import type { ProviderListEntry } from '@/lib/models-catalog'
import { accountOf } from '@/lib/provider-accounts'
import { cn } from '@/lib/utils'
import { useUnsavedGuard } from '@/pages/Configuration/tabs/WorkersTab/useUnsavedGuard'
import type {
  ModelId,
  ModelOption,
  SpeedLevel,
  ThinkingLevel,
} from '@/types/chat'
import { AddProviderPanel } from './AddProviderPanel'
import { agentOptionsLabel } from './agent-options/AgentOptionsMenu'
import { AgentOptionsPanel } from './agent-options/AgentOptionsPanel'
import type { AgentOptionsHandle } from './agent-options/use-agent-options'
import { BankPickerPanel } from './BankPicker'
import { ChatOptionsMenu } from './ChatOptionsMenu'
import type { QuietControl } from './composer/quiet-controls'
import { ComposerPickerListContext } from './composer/worker-controls'
import {
  DirectoryPicker,
  type FolderPickerProps,
  type WorktreePickerOptions,
} from './DirectoryPicker'
import { ModelIdentityMeta } from './ModelIdentity'
import { ModelPickerPanel } from './ModelPicker'
import type { ProviderOptionSelection } from './model-picker/lib/types'
import type { HarnessChoice } from './model-picker/types'
import {
  formatProviderLabel,
  getModelPresentation,
  providerForModel,
} from './model-picker-presentation'
import { ProviderConfigurationPanel } from './ProviderConfigurationPanel'
import { ProviderIcon } from './ProviderIcon'

type ChatSettingsPage =
  | 'settings'
  | 'model'
  | 'provider-config'
  | 'add-provider'
  | 'permissions'
  | 'full-permissions'
  | 'agent'
  | 'memory'
  | 'agent-options'
  | 'directory'

/** How long a worker's control may take to draw what the caret is meant for. */
const TARGET_COMES_MS = 2000

const MODEL_PAGES: ReadonlySet<ChatSettingsPage> = new Set([
  'model',
  'add-provider',
  'provider-config',
])

/** Where the settings open: the list, one choice, or the list at the branch. */
export type ChatSettingsStart =
  | 'settings'
  | 'permissions'
  | 'directory'
  | 'branch'

interface ChatSettingsSheetProps {
  open: boolean
  /**
   * A phone's sheet, opened by the composer, or a desktop's menu behind its
   * own "Chat options" button. The list and its pages are the same.
   */
  presentation?: 'sheet' | 'menu'
  /** The menu's button is gone with its last entry; what it holds may stay. */
  hidden?: boolean
  /** Opened for one choice, it closes once that is made. */
  openAt?: ChatSettingsStart
  onOpenChange: (open: boolean) => void
  model: ModelId | null
  modelOptions: ModelOption[]
  /** The chat's harness, whose favorites the model page shows. */
  harness?: string
  /** Every harness, when this chat can choose one. */
  harnessChoice?: HarnessChoice
  /** Why the model can't be changed; its page still opens and says so. */
  modelLockedReason?: string | null
  /** See `ComposerModelsHost.switching`. */
  modelSwitching?: boolean
  /** The harness's own providers; absent for iii's, which are set up here. */
  modelProviders?: ProviderListEntry[]
  showReasoningEffort?: boolean
  catalogLoading?: boolean
  permissionMode: PermissionMode
  /** Why this console may not change it, when it may not. */
  permissionModeLocked?: string | null
  /** Its reason is being read: ask whether it still holds. */
  onReadPermissionMode?: () => void
  permissionModeLoading?: boolean
  showPermissionMode?: boolean
  /** Shown in place of the mode in a chat it does not decide. */
  permissionNote?: PermissionNote | null
  thinkingLevel: ThinkingLevel
  /** The chat's chosen speed; see `ModelPickerProps.speed`. */
  speed?: SpeedLevel
  onSpeedChange?: (next: SpeedLevel) => void
  /** See `ComposerModelsHost.modelOptions`; `modelOptions` here is the catalog. */
  modelOptionChoices?: ProviderOptionSelection[]
  onModelOptionsChange?: (next: ProviderOptionSelection[]) => void
  modelOptionsError?: string | null
  showWorkingDir?: boolean
  workingDir?: string | null
  showMemoryBank?: boolean
  memoryBank?: string | null
  workingDirLocked?: boolean
  workingDirError?: string | null
  defaultWorkingDir?: string | null
  worktreePicker?: WorktreePickerOptions
  workingDirNoProject?: FolderPickerProps['noProject']
  disabled?: boolean
  /** Why some of it is off right now. */
  offReason?: string
  /** False beside a model button, which says more than a row here could. */
  showModel?: boolean
  /** Disable only model/reasoning while leaving other chat settings usable. */
  modelDisabled?: boolean
  onModelChange: (next: ModelId, thinkingLevel?: ThinkingLevel) => unknown
  onMemoryBankChange?: (next: string | null) => void
  onWorkingDirChange?: (next: string) => void
  onThinkingLevelChange: (next: ThinkingLevel) => void
  onPermissionModeChange: (next: PermissionMode) => void
  /** A phone composer has no attach button of its own: it lives here. */
  onAttachFiles?: () => void
  /** Attaching follows the editor, not the turn options: a queued message
 can still take files mid-stream. Defaults to `disabled`. */
  attachDisabled?: boolean
  /** Put the draft aside, or get one back. */
  stash?: { label: string; onPress: () => void }
  /**
   * A worker's per-session controls (the judge picker): on a phone they
   * live here, under the model, instead of on the one-row toolbar.
   */
  controls?: ReactNode
  /** Those of them that only follow their default, on a desktop. */
  quietControls?: readonly QuietControl[]
  onQuietControl?: (id: string) => void
  /** A worker's controls that belong to the folder (its branch). */
  projectControls?: ReactNode
  /** The chat's agent profile; its picker draws the page into `pageRef`. */
  agent?: { name: string; pageRef: (page: HTMLElement | null) => void }
  /** Starts the "/" menu in the message; absent while nothing can be typed. */
  onCommands?: () => void
  /** An ACP agent's mode and other options for this chat; null hides them. */
  agentOptions?: AgentOptionsHandle | null
  /** A turn runs: an option changed now reaches the agent with the next message. */
  running?: boolean
  /** Options follow the composer, not the turn: usable while a turn runs. */
  agentOptionsDisabled?: boolean
}

interface SettingsSectionProps {
  id: string
  label: string
  children: ReactNode
  className?: string
}

function SettingsSection({
  id,
  label,
  children,
  className,
}: SettingsSectionProps) {
  const menu = useContext(SheetDensityContext) === 'menu'
  return (
    <section
      aria-labelledby={id}
      className={cn(
        menu ? 'not-first:border-t border-edge p-1' : 'divide-y divide-edge',
        className,
      )}
    >
      <h3
        id={id}
        // Heard, not seen: a row says what it is.
        className="sr-only"
      >
        {label}
      </h3>
      {children}
    </section>
  )
}

function directoryName(path: string | null | undefined): string {
  if (!path) return 'Choose directory'
  return path.split('/').filter(Boolean).at(-1) ?? path
}

/**
 * The chat's settings as one sheet on a phone and one menu on a desktop, with
 * an in-place navigation stack.
 * Every drill-in selector replaces the current page instead of opening a
 * competing portal, so pointer events and focus stay owned by one sheet.
 */
export function ChatSettingsSheet({
  open,
  presentation = 'sheet',
  hidden = false,
  openAt = 'settings',
  onOpenChange,
  model,
  modelOptions,
  harness,
  harnessChoice,
  modelLockedReason,
  modelSwitching,
  modelProviders,
  showReasoningEffort,
  catalogLoading,
  permissionMode,
  permissionModeLocked,
  onReadPermissionMode,
  permissionModeLoading,
  showPermissionMode = true,
  permissionNote,
  thinkingLevel,
  speed,
  onSpeedChange,
  modelOptionChoices,
  onModelOptionsChange,
  modelOptionsError,
  showWorkingDir,
  workingDir,
  showMemoryBank,
  memoryBank,
  workingDirLocked,
  workingDirError,
  defaultWorkingDir,
  worktreePicker,
  workingDirNoProject,
  disabled,
  offReason,
  showModel = true,
  modelDisabled,
  onModelChange,
  onMemoryBankChange,
  onWorkingDirChange,
  onThinkingLevelChange,
  onPermissionModeChange,
  stash,
  onAttachFiles,
  attachDisabled,
  controls,
  quietControls = [],
  onQuietControl,
  onCommands,
  projectControls,
  agent,
  agentOptions,
  running = false,
  agentOptionsDisabled,
}: ChatSettingsSheetProps) {
  const navigation = useSheetNavigation<ChatSettingsPage>('settings')
  const { push, reset, back } = navigation
  const locked = Boolean(permissionModeLocked)
  const readsPermissions = open && navigation.page === 'permissions'
  // biome-ignore lint/correctness/useExhaustiveDependencies: once each time the page opens
  useEffect(() => {
    if (readsPermissions && locked) onReadPermissionMode?.()
  }, [readsPermissions])
  // Nothing to confirm any more: back to the page that says why.
  const confirms = navigation.page === 'full-permissions'
  useLayoutEffect(() => {
    if (confirms && locked) back()
  }, [confirms, locked, back])
  useLayoutEffect(() => {
    if (open && (openAt === 'permissions' || openAt === 'directory'))
      push(openAt)
    else reset()
  }, [open, openAt, push, reset])
  // A choice that is gone meanwhile leaves the list, not an empty page.
  const gone =
    (navigation.page === 'agent' && !agent) ||
    (MODEL_PAGES.has(navigation.page) && !showModel) ||
    (navigation.page.endsWith('permissions') && !showPermissionMode) ||
    (navigation.page === 'memory' && !showMemoryBank) ||
    (navigation.page === 'directory' && !showWorkingDir)
  const page = gone ? 'settings' : navigation.page
  const contentRef = useRef<HTMLDivElement>(null)
  // The row stays and its control waits until the menu has closed: a closing
  // menu takes back the focus that a vanished row or an opening control took.
  const chosenControl = useRef<string | null>(null)
  const startsCommands = useRef(false)
  const branchDone = useRef(false)
  /** What the caret goes to, where it was opened for one choice. */
  const target =
    openAt === 'directory' && page === 'directory'
      ? 'input'
      : openAt === 'branch' && page === 'settings'
        ? '[data-project-controls] button'
        : null
  useEffect(() => {
    if (!open) branchDone.current = false
    // Back in the list from another choice, the branch isn't asked for again.
    if (!open || !target || branchDone.current) return
    const until = performance.now() + TARGET_COMES_MS
    let frame = 0
    const take = () => {
      const content = contentRef.current
      const found = content?.querySelector<HTMLElement>(target)
      const dialog = document.activeElement?.closest('[role="dialog"]')
      branchDone.current = openAt === 'branch'
      // A worker's control can still be drawing itself, and another dialog
      // keeps the focus it has.
      if (found && (!dialog || dialog.contains(content))) found.focus()
      else if (performance.now() < until) frame = requestAnimationFrame(take)
    }
    // Whoever goes on by hand meanwhile keeps the place they went to.
    const stop = () => cancelAnimationFrame(frame)
    // After the palette has given the focus back.
    frame = requestAnimationFrame(take)
    document.addEventListener('keydown', stop, true)
    document.addEventListener('pointerdown', stop, true)
    return () => {
      stop()
      document.removeEventListener('keydown', stop, true)
      document.removeEventListener('pointerdown', stop, true)
    }
  }, [open, openAt, target])
  const [configurationProvider, setConfigurationProvider] = useState<
    string | null
  >(null)
  const configurationGuard = useUnsavedGuard()
  const ctxProviders = useConversationsCtxOptional()?.presentProviders ?? []
  const providers = modelProviders ?? ctxProviders
  const modelOff = (disabled && !modelLockedReason) || modelDisabled
  const accounts = useModelAccounts(providers)
  const modelPresentation = getModelPresentation(model, modelOptions, providers)
  // A harness that chooses its own model lists none, so none is missing.
  const modelMissing =
    !catalogLoading &&
    modelPresentation.unavailable === true &&
    harnessChoice?.entries.find(({ id }) => id === harness)?.capabilities
      .model !== false
  const modelProviderId = providerForModel(model ?? undefined)
  const openProviderConfiguration = (providerId: string) => {
    setConfigurationProvider(providerId)
    navigation.push('provider-config')
  }

  function handleOpenChange(next: boolean) {
    if (next) {
      onOpenChange(true)
      return
    }
    configurationGuard.tryNavigate(() => {
      setConfigurationProvider(null)
      onOpenChange(false)
    })
  }
  // Opened for this choice alone: done with it.
  const leave = () => {
    if (page === openAt) handleOpenChange(false)
    else navigation.back()
  }
  const listsFolder = Boolean(showWorkingDir && onWorkingDirChange)
  // Once a worker's control was here it stays, whatever page is shown and also
  // after this closes: one that is making a worktree still moves the chat.
  const hadControls = useRef(false)
  if (open && listsFolder && projectControls) hadControls.current = true
  const keeps = hadControls.current && Boolean(projectControls)
  const menu = presentation === 'menu'
  const ModeIcon = permissionModeLoading
    ? Shield
    : PERMISSION_MODE_ICONS[permissionMode]
  const backLabel = menu ? 'Back to chat options' : 'Back to chat settings'

  const list = (
    <>
      {onAttachFiles ? (
        <SettingsSection id="chat-settings-files" label="Files">
          <SheetMenuRow
            label="Attach files"
            icon={<Paperclip className="size-4.5" aria-hidden />}
            showChevron={false}
            disabled={attachDisabled ?? disabled}
            onClick={onAttachFiles}
          />
        </SettingsSection>
      ) : null}
      {stash ? (
        <SettingsSection id="chat-settings-stash" label="Draft">
          <SheetMenuRow
            label={stash.label}
            icon={<Bookmark className="size-4.5" aria-hidden />}
            onClick={stash.onPress}
          />
        </SettingsSection>
      ) : null}
      {showModel ? (
        <SettingsSection id="chat-settings-model" label="Model">
          <SheetMenuRow
            label={modelPresentation.label}
            value={
              modelPresentation.provider ? (
                <span className="inline-flex items-center gap-1.5">
                  <ModelIdentityMeta
                    providerId={modelProviderId}
                    providerLabel={modelPresentation.provider}
                    provider={providers.find((p) => p.id === modelProviderId)}
                    account={accountOf(accounts, modelProviderId)}
                  />
                  {modelMissing ? (
                    <span className="text-warn">Unavailable</span>
                  ) : null}
                </span>
              ) : undefined
            }
            icon={<Sparkles className="size-4.5" aria-hidden />}
            disabled={modelOff || (catalogLoading && !harnessChoice)}
            onClick={() => {
              harnessChoice?.onOpen()
              navigation.push('model')
            }}
          />
        </SettingsSection>
      ) : null}
      {controls ? (
        <SettingsSection id="chat-settings-session" label="Session">
          <div className="grid grid-cols-[1fr_auto] items-center gap-x-3 px-3 py-2 [&>:first-child]:font-medium [&>:first-child]:text-base [&>:first-child]:text-ink">
            <ComposerPickerListContext.Provider value={true}>
              {controls}
            </ComposerPickerListContext.Provider>
          </div>
        </SettingsSection>
      ) : null}

      {showPermissionMode ||
      permissionNote ||
      agent ||
      (showMemoryBank && onMemoryBankChange) ||
      quietControls.length > 0 ||
      agentOptions ? (
        <SettingsSection id="chat-settings-behavior" label="Behavior">
          {permissionNote ? (
            <SheetMenuRow
              label={
                <span className="block py-2.5">
                  Permissions
                  <span className="block font-normal text-ink-faint">
                    {permissionNote.label}
                  </span>
                  <span className="block text-sm font-normal text-ink-faint">
                    {permissionNote.description}
                  </span>
                </span>
              }
              icon={
                <PermissionNoteIcon
                  note={permissionNote}
                  className="size-4.5"
                />
              }
              onClick={() => {
                handleOpenChange(false)
                openPermissionNote(permissionNote)
              }}
            />
          ) : showPermissionMode ? (
            <SheetMenuRow
              label="Permissions"
              value={
                <span className="capitalize">
                  {permissionModeLoading ? 'Loading' : permissionMode}
                </span>
              }
              icon={<ModeIcon className="size-4.5" aria-hidden />}
              disabled={disabled || permissionModeLoading}
              onClick={() => navigation.push('permissions')}
            />
          ) : null}
          {agent ? (
            <SheetMenuRow
              label="Agent"
              value={agent.name}
              icon={<Bot className="size-4.5" aria-hidden />}
              onClick={() => navigation.push('agent')}
            />
          ) : null}
          {showMemoryBank && onMemoryBankChange ? (
            <SheetMenuRow
              label="Memory"
              value={memoryBank ?? 'Auto'}
              icon={<Brain className="size-4.5" aria-hidden />}
              disabled={disabled}
              onClick={() => navigation.push('memory')}
            />
          ) : null}
          {quietControls.map(({ id, label }) => (
            <SheetMenuRow
              key={id}
              label={label}
              value="Default"
              icon={<SlidersHorizontal className="size-4.5" aria-hidden />}
              onClick={() => {
                chosenControl.current = id
                handleOpenChange(false)
              }}
            />
          ))}
          {agentOptions ? (
            <SheetMenuRow
              label="Mode"
              value={agentOptionsLabel(agentOptions.view)}
              icon={<SlidersHorizontal className="size-4.5" aria-hidden />}
              disabled={agentOptionsDisabled}
              onClick={() => {
                agentOptions.refresh()
                navigation.push('agent-options')
              }}
            />
          ) : null}
        </SettingsSection>
      ) : null}

      {listsFolder || keeps ? (
        <SettingsSection
          id="chat-settings-environment"
          label="Environment"
          // The folder is in sight elsewhere, and a control still at work here.
          className={listsFolder ? undefined : 'hidden'}
        >
          <SheetMenuRow
            label="Folder"
            value={
              workingDirNoProject?.selected
                ? 'No project'
                : directoryName(workingDir)
            }
            icon={<FolderGlyph className="size-4.5" />}
            disabled={disabled || workingDirLocked}
            onClick={() => navigation.push('directory')}
          />
          {projectControls ? (
            <div
              data-project-controls=""
              className="flex min-w-0 flex-wrap items-center gap-2 px-3 py-1 has-[>[data-iii-ui]:only-child:empty]:hidden"
            >
              {projectControls}
            </div>
          ) : null}
        </SettingsSection>
      ) : null}
      {onCommands ? (
        <SettingsSection id="chat-settings-commands" label="Commands">
          <SheetMenuRow
            label="Commands and skills"
            icon={<Command className="size-4.5" aria-hidden />}
            showChevron={false}
            onClick={() => {
              startsCommands.current = true
              handleOpenChange(false)
            }}
          />
        </SettingsSection>
      ) : null}
    </>
  )
  const pages = (
    <>
      {page === 'model' ? (
        <SheetPage
          title="Model & reasoning"
          description="Choose the model and its options."
          onBack={navigation.back}
          backLabel={backLabel}
          contentClassName="flex overflow-hidden"
        >
          <ModelPickerPanel
            onClose={() => handleOpenChange(false)}
            value={model}
            options={modelOptions}
            harness={harness}
            choice={harnessChoice}
            providers={modelProviders}
            lockedReason={
              modelLockedReason ??
              (modelOff ? 'The model can’t be changed right now.' : null)
            }
            switching={modelSwitching}
            thinkingLevel={thinkingLevel}
            onChange={(next, effort) => {
              const result = onModelChange(next, effort)
              if (result instanceof Promise) handleOpenChange(false)
              return result
            }}
            onThinkingLevelChange={onThinkingLevelChange}
            speed={speed}
            onSpeedChange={onSpeedChange}
            modelOptions={modelOptionChoices}
            onModelOptionsChange={onModelOptionsChange}
            optionsError={modelOptionsError}
            takesEffort={showReasoningEffort}
            showProviderConfiguration={modelProviders === undefined}
            onAddProvider={() => navigation.push('add-provider')}
            loading={catalogLoading}
          />
        </SheetPage>
      ) : null}

      {page === 'add-provider' ? (
        <SheetPage
          title="Providers"
          description="Set one up, or add another from the workers registry."
          onBack={navigation.back}
          backLabel="Back to models"
          contentClassName="flex flex-col overflow-hidden"
        >
          {/* iii's own, also in an agent's chat; the registry's list
                leaves out what is there already. */}
          {ctxProviders.length > 0 ? (
            <div className="max-h-2/5 shrink-0 overflow-y-auto px-4 pb-3">
              <SheetMenuGroup>
                {ctxProviders.map((provider) => (
                  <SheetMenuRow
                    key={provider.id}
                    label={
                      formatProviderLabel(provider.id) ?? provider.display_name
                    }
                    value={provider.configured === false ? 'Not set up' : ''}
                    icon={
                      <ProviderIcon
                        iconSvg={provider.icon_svg}
                        label={provider.display_name ?? provider.id}
                        providerId={provider.id}
                      />
                    }
                    onClick={() => openProviderConfiguration(provider.id)}
                  />
                ))}
              </SheetMenuGroup>
            </div>
          ) : null}
          <AddProviderPanel
            disabled={disabled || modelDisabled}
            onConfigureProvider={openProviderConfiguration}
          />
        </SheetPage>
      ) : null}

      {page === 'provider-config' && configurationProvider ? (
        <SheetPage
          title={
            formatProviderLabel(configurationProvider) ?? configurationProvider
          }
          description="Credentials and provider-specific settings."
          onBack={() =>
            configurationGuard.tryNavigate(() => {
              navigation.back()
              setConfigurationProvider(null)
            })
          }
          backLabel="Back to providers"
          contentClassName="flex overflow-hidden"
        >
          <ProviderConfigurationPanel
            providerId={configurationProvider}
            onDirtyChange={configurationGuard.setDirty}
            // Or a long save error widens it past the sheet, buttons and all.
            className="min-w-0"
          />
        </SheetPage>
      ) : null}

      {page === 'permissions' ? (
        <SheetPage
          title="Permissions"
          description="Control when functions require your approval."
          onBack={navigation.back}
          backLabel={backLabel}
          contentClassName="px-4 pb-4"
        >
          <PermissionModePickerPanel
            value={permissionModeLoading ? null : permissionMode}
            disabled={disabled || permissionModeLoading}
            lockedReason={permissionModeLocked}
            // Opened for this choice alone: the one that holds will do.
            onReselect={openAt === 'permissions' ? leave : undefined}
            onRequestFull={() => navigation.push('full-permissions')}
            onChange={(next) => {
              onPermissionModeChange(next)
              leave()
            }}
          />
        </SheetPage>
      ) : null}

      {page === 'full-permissions' ? (
        <SheetPage
          title="Enable full permissions?"
          onBack={navigation.back}
          backLabel="Back to permissions"
          contentClassName="px-4 pb-4"
        >
          <FullModeConfirmContent
            onCancel={navigation.back}
            onConfirm={() => {
              onPermissionModeChange('full')
              if (openAt === 'permissions') handleOpenChange(false)
              else navigation.reset()
            }}
          />
        </SheetPage>
      ) : null}

      {page === 'agent' && agent ? (
        <SheetPage
          title="Agent"
          onBack={navigation.back}
          backLabel={backLabel}
          contentClassName="flex flex-col overflow-hidden"
        >
          <div ref={agent.pageRef} className="flex min-h-0 flex-1 flex-col" />
        </SheetPage>
      ) : null}

      {page === 'memory' && onMemoryBankChange ? (
        <SheetPage
          title="Memory"
          description="Choose which memory bank feeds the next turn."
          onBack={navigation.back}
          backLabel={backLabel}
          contentClassName="px-4 pb-4"
        >
          <BankPickerPanel
            value={memoryBank ?? null}
            disabled={disabled}
            onChange={(next) => {
              onMemoryBankChange(next)
              leave()
            }}
          />
        </SheetPage>
      ) : null}

      {page === 'agent-options' ? (
        <SheetPage
          title="Mode"
          description="How the agent works in this chat."
          onBack={navigation.back}
          backLabel={backLabel}
        >
          {agentOptions ? (
            <AgentOptionsPanel
              options={agentOptions}
              running={running}
              disabled={agentOptionsDisabled}
            />
          ) : (
            <p className="px-5 pb-4 text-sm text-ink-faint">
              This agent has no options now.
            </p>
          )}
        </SheetPage>
      ) : null}

      {page === 'directory' && onWorkingDirChange ? (
        <SheetPage
          title="Working directory"
          description={
            worktreePicker?.enabled
              ? 'Choose a saved folder, browse for one, or pick a managed worktree.'
              : 'Choose a saved folder or browse for one.'
          }
          onBack={navigation.back}
          backLabel={backLabel}
          // Opened for this alone, it starts in its search field.
          focusBack={openAt !== 'directory'}
          contentClassName="overflow-hidden"
        >
          <DirectoryPicker
            value={workingDir ?? null}
            onChange={onWorkingDirChange}
            onSelect={leave}
            presentation="embedded"
            locked={workingDirLocked}
            disabled={disabled || workingDirLocked}
            externalError={workingDirError}
            defaultDir={defaultWorkingDir}
            worktrees={worktreePicker}
            noProject={workingDirNoProject}
          />
        </SheetPage>
      ) : null}
    </>
  )

  // What its rows lead to outside waits until it no longer holds the focus.
  const onClosed = () => {
    const id = chosenControl.current
    chosenControl.current = null
    if (id !== null) onQuietControl?.(id)
    if (startsCommands.current) onCommands?.()
    startsCommands.current = false
  }

  if (menu) {
    return (
      <ChatOptionsMenu
        open={open && !hidden}
        hidden={hidden}
        onOpenChange={handleOpenChange}
        onClosed={onClosed}
        atList={page === 'settings'}
        keepMounted={keeps}
        className={
          page === 'directory' ? 'h-[min(24rem,var(--available-height))]' : ''
        }
      >
        <div ref={contentRef} className="contents">
          <div
            hidden={page !== 'settings'}
            className="min-h-0 overflow-y-auto overscroll-contain"
          >
            {offReason ? (
              <p className="px-3 pt-2 pb-1 text-xs text-ink-faint">
                {offReason}
              </p>
            ) : null}
            {list}
          </div>
          {pages}
        </div>
      </ChatOptionsMenu>
    )
  }

  return (
    <BottomSheet
      open={open}
      onOpenChange={handleOpenChange}
      onOpenChangeComplete={(next) => {
        if (!next) onClosed()
      }}
    >
      <BottomSheetContent
        keepMounted={keeps}
        className={cn(
          'mx-auto max-w-115',
          page === 'directory' && 'h-[min(36rem,calc(100dvh-1.5rem))]',
          // The composer's model sheet, and like it one height on all three
          // pages: a search or a short list does not resize it.
          MODEL_PAGES.has(page) && 'h-[min(82dvh,720px)]',
        )}
      >
        <div ref={contentRef} className="contents">
          {page === 'settings' || keeps ? (
            <SheetPage
              className={page === 'settings' ? undefined : 'hidden'}
              // The page in sight names the sheet.
              dialogSemantics={page === 'settings'}
              title="Chat settings"
              description={offReason ?? 'Applies to your next message.'}
              contentClassName="px-4 pb-1"
            >
              <SheetMenuGroup>{list}</SheetMenuGroup>
            </SheetPage>
          ) : null}
          {pages}
        </div>
      </BottomSheetContent>
    </BottomSheet>
  )
}
