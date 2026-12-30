import { ArrowUpRight } from '@iii-workers/icons'
import { type Msg, msg, part, plural, T, useGT, useMessages } from 'gt-react'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { AutocompactDialog } from '@/components/chat/AutocompactDialog'
import { ClaudeAccountsDialog } from '@/components/chat/ClaudeAccountsDialog'
import { FullModeConfirmDialog } from '@/components/permissions/FullModeConfirmDialog'
import { ProjectDialog } from '@/components/projects/ProjectDialog'
import { ProjectIcon } from '@/components/projects/ProjectIcon'
import { Button } from '@/components/shadcn/button'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/shadcn/select'
import { Switch } from '@/components/shadcn/switch'
import { SidebarRowLayoutRow } from '@/components/sidebar/row-layout/SidebarRowLayoutRow'
import { RowSwipeSettings } from '@/components/sidebar/row-swipe/RowSwipeSettings'
import { Pressable } from '@/components/ui/Pressable'
import { useChatProjects } from '@/hooks/use-chat-projects'
import { useChatSettings } from '@/hooks/use-chat-settings'
import { useFunctionsCatalog } from '@/hooks/use-functions-catalog'
import { hashForWorkersConfiguration } from '@/hooks/use-hash-route'
import { TOUCH_FIRST_QUERY, useMediaQuery } from '@/hooks/use-media-query'
import { useTabLimit } from '@/hooks/use-tab-limit'
import type { ThemePreference } from '@/hooks/use-theme'
import { useShownLanguage } from '@/i18n/language'
import {
  SETTINGS_TITLE as AUTOCOMPACT_TITLE,
  settingsRowText as autocompactRowText,
} from '@/lib/autocompact'
import { getDefaultBackend } from '@/lib/backend'
import {
  autoAllowSeedFromRules,
  loadStoredDefaults,
  reasonOf,
  saveApprovalGateDefaults,
} from '@/lib/backend/approval-gate-config'
import { watchApprovalGateEntry } from '@/lib/backend/approval-gate-watch'
import type { PermissionMode } from '@/lib/backend/approval-settings'
import { type ChatProject, tildePath } from '@/lib/backend/projects'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import { SCREEN_TITLE } from '@/lib/claude-accounts-words'
import { saveComposerChoice, useComposerChoice } from '@/lib/composer-choice'
import { useConversationsCtxOptional } from '@/lib/conversations-context'
import { errText } from '@/lib/errors'
import { saveFoldUpdates, useFoldUpdates } from '@/lib/fold-updates'
import { shortcutPlatform } from '@/lib/keybindings/bindings'
import {
  type NewChatMode,
  saveNewChatMode,
  useNewChatMode,
} from '@/lib/new-chat-mode'
import { requestOnboardingWizard } from '@/lib/onboarding/open'
import { useOpenItemsHere } from '@/lib/open-item'
import { requestPaletteOpen } from '@/lib/palette/open-request'
import { noteSave } from '@/lib/save-notices'
import { setSavedCopyOn, useSavedCopyOn } from '@/lib/saved-copy/setting'
import { type SendKey, saveSendKey, useSendKey } from '@/lib/send-key'
import { requestShortcutsDialog } from '@/lib/shortcuts-request'
import {
  saveSkillPhrasesOn,
  useSkillPhrasesOn,
} from '@/lib/skill-phrase-source'
import { setTimeZoneTold, useTimeZoneTold } from '@/lib/time-zone'
import {
  SettingsList,
  SettingsPageBody,
  SettingsRow,
  SettingsSection,
} from '../components/primitives'
import { GENERAL_ANCHOR } from '../lib/general-settings-index'
import { AllowlistDialog } from './AllowlistDialog'
import { AppearanceRows } from './AppearanceRows'
import { AskProjectRow } from './AskProjectRow'
import { CarryOnRow } from './CarryOnRow'
import { ChatDetailRow } from './ChatDetailRow'
import { ChatPictureRow } from './ChatPictureRow'
import { DateTimeRows } from './DateTimeRows'
import { DiffsSection } from './DiffsSection'
import { FileLinksRow } from './FileLinksRow'
import { FollowUpRow } from './FollowUpRow'
import { GateListRows } from './GateListRows'
import { HarnessesSection } from './HarnessesSection'
import { LanguageRow } from './LanguageRow'
import { LinkBrowserRow } from './LinkBrowserRow'
import { MessageDeviceRows } from './MessageDeviceRows'
import { NewChatsSection } from './NewChatsSection'
import { NextPromptRow } from './NextPromptRow'
import { NotificationsSection } from './NotificationsSection'
import { OwnCssRow } from './OwnCssRow'
import { PrivacySection } from './PrivacySection'
import { RepositoriesSection } from './RepositoriesSection'
import { SkillMeaningRow } from './SkillMeaningRow'
import { SkipPermissionsRow } from './SkipPermissionsRow'
import { ThemeRows } from './ThemeRows'
import { ToolSwitchesRow } from './ToolSwitchesRow'
import { WorktreeRows } from './WorktreeRows'

// Provider credentials + settings live in the llm-router configuration entry.
const HARNESS_CONFIG_HASH = hashForWorkersConfiguration('llm-router')
// Shell's permanent `fs.host_roots` list — do NOT build a second editor for
// it here; deep-link to the worker-owned configuration interface instead.
const SHELL_CONFIG_HASH = hashForWorkersConfiguration('ide')
// The workspace tab limit lives in the ADE's own configuration entry
// (`tabs.limit`), edited through its schema-driven form like the port.
const TAB_LIMIT_CONFIG_HASH = hashForWorkersConfiguration('console', [
  'tabs',
  'limit',
])

type Label = string | Msg

const THEME_OPTIONS: { value: ThemePreference; label: Label }[] = [
  { value: 'light', label: msg({ context: 'colour theme' })`Light` },
  { value: 'system', label: msg({ context: 'follow the device' })`System` },
  { value: 'dark', label: msg({ context: 'colour theme' })`Dark` },
]

const NEW_CHAT_MODE_OPTIONS: { value: NewChatMode; label: Label }[] = [
  { value: 'page', label: msg('Blank chat') },
  { value: 'dialog', label: msg('Quick dialog') },
]

/* Spelled out rather than as key caps, so the closed trigger reads at a
 glance; Cmd on a Mac, Ctrl everywhere else. */
function buildSendKeyOptions(): { value: SendKey; label: string }[] {
  const mac = shortcutPlatform() === 'mac'
  return [
    { value: 'enter', label: 'Enter' },
    { value: 'mod-enter', label: `${mac ? 'Cmd' : 'Ctrl'} + Enter` },
    { value: 'alt-enter', label: `${mac ? 'Option' : 'Alt'} + Enter` },
    { value: 'shift-enter', label: 'Shift + Enter' },
  ]
}

const PERMISSION_MODE_OPTIONS: { value: PermissionMode; label: Label }[] = [
  { value: 'manual', label: msg({ context: 'permission mode' })`Manual` },
  { value: 'auto', label: msg({ context: 'permission mode' })`Auto` },
  { value: 'full', label: msg({ context: 'permission mode' })`Full` },
]

/** The options of a dropdown, in the page's language. */
function useOptions<Value extends string>(
  options: readonly { value: Value; label: Label }[],
) {
  const m = useMessages()
  return options.map(({ value, label }) => ({ value, label: m(label) }))
}

/* A row's dropdown: the shadcn trigger at Linear's width, white on the
 card so it reads as a control and not a chip. */
const ROW_SELECT_TRIGGER =
  'h-9 min-w-40 border-border bg-card text-sm hover:bg-surface-hover'

interface ConsoleSettingsTabProps {
  theme: ThemePreference
  onThemeChange: (next: ThemePreference) => void
  /** Close settings: "Run setup" closes them before the wizard opens, so
   *  the chat or tour it starts is not hidden behind this page. */
  onClose?: () => void
  /** A text typed in here isn't in use yet: ask before leaving. */
  onDirtyChange?: (dirty: boolean) => void
}

/**
 * Console-level preferences: theme, sounds, permission defaults, workspace
 * limits and links into the worker-owned provider and filesystem forms.
 * Extracted from the modal shell so global Settings can host worker sections
 * and future surfaces without nesting unrelated logic.
 */
export function ConsoleSettingsTab({
  theme,
  onThemeChange,
  onClose,
  onDirtyChange,
}: ConsoleSettingsTabProps) {
  // The permissions section only applies when the optional approval-gate worker
  // is connected (it owns `approval::*` + the config entry). Absent → hide the
  // whole section and skip the config read so it can't error. Outside the
  // provider (Storybook) the context is null; treat that as available.
  const ctx = useConversationsCtxOptional()
  const approvalGateAvailable = ctx ? ctx.approvalGateAvailable : true
  const tabLimit = useTabLimit()
  // Chat › Projects and Session descriptions (chat-projects §1.3.7): only on
  // an engine that has them.
  const realBackend = getDefaultBackend().id === 'real'
  const chatCaps = useChatCapabilities(realBackend)
  const chatProjects = useChatProjects(realBackend)
  const chatSettings = useChatSettings(realBackend)
  const [editingProject, setEditingProject] = useState<ChatProject | null>(null)
  const [descriptionsError, setDescriptionsError] = useState<string | null>(
    null,
  )
  // Chat › Claude Code accounts (chat-projects §4.3.1): on an engine with
  // `harness::retry`; the dialog says what tmux needs short of the whole
  // feature (§4.3.6).
  const [claudeAccountsOpen, setClaudeAccountsOpen] = useState(false)
  // Chat › Auto-compact (chat-projects §3.3.1): on a phase-3 harness that
  // also has the chat settings, where the global value is written.
  const [autocompactOpen, setAutocompactOpen] = useState(false)
  const newChatMode = useNewChatMode()
  const savedCopyOn = useSavedCopyOn()
  const sendKey = useSendKey()
  const composer = useComposerChoice()
  const skillPhrasesOn = useSkillPhrasesOn()
  const timeZoneTold = useTimeZoneTold()
  const [{ openItemsHere }, setOpenItems] = useOpenItemsHere()
  const sendKeyOptions = useMemo(buildSendKeyOptions, [])
  const gt = useGT()
  const language = useShownLanguage()
  const themeOptions = useOptions(THEME_OPTIONS)
  const newChatOptions = useOptions(NEW_CHAT_MODE_OPTIONS)
  const permissionOptions = useOptions(PERMISSION_MODE_OPTIONS)
  const touchFirst = useMediaQuery(TOUCH_FIRST_QUERY)
  const foldUpdates = useFoldUpdates()

  // Deployment defaults from the approval-gate configuration entry (single source).
  const [defaultMode, setDefaultMode] = useState<PermissionMode>('manual')
  const [allowlist, setAllowlist] = useState<string[]>([])
  // True only once the saved defaults are in hand. Until then (and after a
  // failed load) the mode and allowlist stay read-only: a write made against
  // the placeholders would replace the real allowlist with an empty one.
  const [loaded, setLoaded] = useState(false)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [pendingFull, setPendingFull] = useState(false)

  // Clicks made while a save runs go together in the next one, and only the
  // last save's answer sets the page.
  const unsaved = useRef<{ mode: PermissionMode; list: string[] } | null>(null)
  const saving = useRef(false)

  const loadDefaults = useCallback(async () => {
    setLoadError(null)
    try {
      const stored = await loadStoredDefaults()
      // A click made meanwhile is newer than this.
      if (saving.current) return
      setDefaultMode(stored.defaultMode)
      setAllowlist(stored.allowlist)
      setLoaded(true)
    } catch (error) {
      if (saving.current) return
      setLoaded(false)
      setLoadError(reasonOf(error))
    }
  }, [])

  useEffect(() => {
    if (!approvalGateAvailable) return
    void loadDefaults()
    return watchApprovalGateEntry(() => void loadDefaults())
  }, [approvalGateAvailable, loadDefaults])

  const persistDefaults = useCallback(
    async (mode: PermissionMode, list: string[]) => {
      unsaved.current = { mode, list }
      if (saving.current) return
      saving.current = true
      while (unsaved.current) {
        const now = unsaved.current
        unsaved.current = null
        const result = await saveApprovalGateDefaults(now.mode, now.list)
        noteSave(result, 'the default mode and allowlist')
        if (unsaved.current) continue
        if (result.view) {
          setDefaultMode(result.view.default_mode)
          setAllowlist(autoAllowSeedFromRules(result.view.rules))
        } else {
          setLoaded(false)
          setLoadError(result.notSaved)
        }
      }
      saving.current = false
    },
    [],
  )

  const commitMode = useCallback(
    (next: PermissionMode) => {
      setDefaultMode(next)
      void persistDefaults(next, allowlist)
    },
    [allowlist, persistDefaults],
  )

  // Full mode skips every prompt, so it asks once before it becomes the
  // default for new conversations.
  const handleModeChange = useCallback(
    (next: PermissionMode) => {
      if (next === defaultMode) return
      if (next === 'full') {
        setPendingFull(true)
        return
      }
      commitMode(next)
    },
    [commitMode, defaultMode],
  )

  const addAllow = useCallback(
    (functionId: string) => {
      setAllowlist((prev) => {
        if (prev.includes(functionId)) return prev
        const next = [...prev, functionId]
        void persistDefaults(defaultMode, next)
        return next
      })
    },
    [defaultMode, persistDefaults],
  )

  const removeAllow = useCallback(
    (functionId: string) => {
      setAllowlist((prev) => {
        if (!prev.includes(functionId)) return prev
        const next = prev.filter((id) => id !== functionId)
        void persistDefaults(defaultMode, next)
        return next
      })
    },
    [defaultMode, persistDefaults],
  )

  const { functionEntries } = useFunctionsCatalog(getDefaultBackend().id)
  const [allowlistOpen, setAllowlistOpen] = useState(false)
  // Neither comes back by itself, under somebody's next key, once the
  // settings are known again.
  if (!loaded && (pendingFull || allowlistOpen)) {
    setPendingFull(false)
    setAllowlistOpen(false)
  }

  return (
    <SettingsPageBody lang={language}>
      <SettingsSection
        id={GENERAL_ANCHOR.appearance}
        title={gt`Appearance`}
        description={gt`Kept on this device. Date and time formats count for everyone.`}
      >
        <SettingsList>
          <SettingsRow
            id={GENERAL_ANCHOR.theme}
            label={gt`Interface theme`}
            description={gt`System matches your device.`}
            control={
              <Select
                value={theme}
                onValueChange={(value) =>
                  onThemeChange(value as ThemePreference)
                }
                items={themeOptions}
              >
                <SelectTrigger
                  aria-label={gt`Interface theme`}
                  className={ROW_SELECT_TRIGGER}
                >
                  <SelectValue />
                </SelectTrigger>
                <SelectContent align="end" lang={language}>
                  {themeOptions.map((option) => (
                    <SelectItem key={option.value} value={option.value}>
                      {option.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            }
          />
          <LanguageRow />
          <ThemeRows />
          <AppearanceRows />
          <ChatPictureRow />
          <DateTimeRows />
          <OwnCssRow onDirtyChange={onDirtyChange} />
          <SidebarRowLayoutRow id={GENERAL_ANCHOR.chatRows} />
          <RowSwipeSettings id={GENERAL_ANCHOR.rowSwipe} />
        </SettingsList>
      </SettingsSection>

      <DiffsSection />
      <PrivacySection />

      <RepositoriesSection
        chatSettings={chatSettings}
        projects={chatProjects.projects}
        onOpenProject={setEditingProject}
      />

      <NotificationsSection />

      <HarnessesSection onClose={onClose} />

      <NewChatsSection />

      <SettingsSection id={GENERAL_ANCHOR.chat} title={gt`Chat`}>
        <ProjectDialog
          open={editingProject !== null}
          onOpenChange={(open) => {
            if (!open) setEditingProject(null)
          }}
          project={editingProject}
          projects={chatProjects.projects}
          conversations={ctx?.conversations ?? []}
        />
        <ClaudeAccountsDialog
          open={claudeAccountsOpen}
          onOpenChange={setClaudeAccountsOpen}
        />
        {chatCaps.autocompact && chatCaps.chatSettings ? (
          <AutocompactDialog
            open={autocompactOpen}
            onOpenChange={setAutocompactOpen}
          />
        ) : null}
        <SettingsList>
          {chatProjects.available ? (
            <SettingsRow
              id={GENERAL_ANCHOR.projects}
              label={gt`Projects`}
              description={gt`Group folders and the chats started in them.`}
              layout="stacked"
              control={
                <ul className="flex w-full flex-col gap-0.5">
                  {chatProjects.projects.map((project) => (
                    <li key={project.id}>
                      <Pressable
                        onClick={() => setEditingProject(project)}
                        aria-label={gt`Edit project ${{ name: project.name }}`}
                        className="flex min-h-11 w-full items-center gap-2.5 rounded-md px-2 text-left hover:bg-surface-hover"
                      >
                        <ProjectIcon project={project} />
                        <span className="shrink-0 text-sm font-medium text-ink">
                          {project.name}
                        </span>
                        <span className="min-w-0 flex-1 truncate font-mono text-xs text-ink-faint">
                          {project.folders.map(tildePath).join(', ')}
                        </span>
                      </Pressable>
                    </li>
                  ))}
                  <li className="pt-1">
                    <Button
                      type="button"
                      variant="outline"
                      onClick={() =>
                        requestPaletteOpen({ page: 'add-project' })
                      }
                    >
                      <T>Add project</T>
                    </Button>
                  </li>
                </ul>
              }
            />
          ) : null}
          {chatCaps.harnessRetry ? (
            <SettingsRow
              id={GENERAL_ANCHOR.claudeAccounts}
              label={<span lang="en">{SCREEN_TITLE}</span>}
              description={gt`Sign in, and pick an account per project.`}
              action={
                <Button
                  type="button"
                  variant="outline"
                  onClick={() => setClaudeAccountsOpen(true)}
                >
                  {gt({ context: 'button, opens a window' })`Open`}
                </Button>
              }
            />
          ) : null}
          {/* Beside the accounts: Claude Code's other setting
              (claude-code-skip-permissions §5). */}
          <SkipPermissionsRow />
          <WorktreeRows />
          <CarryOnRow />
          <NextPromptRow />
          {chatCaps.autocompact && chatCaps.chatSettings ? (
            <SettingsRow
              id={GENERAL_ANCHOR.autocompact}
              label={<span lang="en">{AUTOCOMPACT_TITLE}</span>}
              description={
                <span lang="en">
                  {autocompactRowText(
                    chatSettings.loaded ? chatSettings.autocompact : undefined,
                  )}
                </span>
              }
              action={
                <Button
                  type="button"
                  variant="outline"
                  onClick={() => setAutocompactOpen(true)}
                >
                  {gt({ context: 'button, opens a window' })`Open`}
                </Button>
              }
            />
          ) : null}
          <ToolSwitchesRow />
          {/* Only while the harness has the tool: one that writes no
              descriptions any more has nothing to switch off. */}
          {chatCaps.chatSettings && chatCaps.setDescription ? (
            <SettingsRow
              id={GENERAL_ANCHOR.sessionDescriptions}
              label={gt`Session descriptions`}
              description={
                descriptionsError !== null
                  ? gt`Not saved: ${{ reason: descriptionsError }}`
                  : gt`No longer shown here, but this harness still writes them. Off saves the extra work.`
              }
              control={
                <span className="flex items-center gap-3 text-sm text-ink">
                  <label
                    htmlFor={`${GENERAL_ANCHOR.sessionDescriptions}-switch`}
                  >
                    <T>Agents keep descriptions up to date</T>
                  </label>
                  <Switch
                    id={`${GENERAL_ANCHOR.sessionDescriptions}-switch`}
                    aria-label={gt`Agents keep descriptions up to date`}
                    checked={chatSettings.agentWrites}
                    onCheckedChange={(checked) => {
                      setDescriptionsError(null)
                      void chatSettings
                        .setAgentWrites(checked === true)
                        .catch((err: unknown) =>
                          setDescriptionsError(errText(err)),
                        )
                    }}
                  />
                </span>
              }
            />
          ) : null}
          <MessageDeviceRows />
          <SettingsRow
            id={GENERAL_ANCHOR.sendKey}
            label={gt`Send messages with`}
            description={`${
              sendKey === 'enter'
                ? gt`Enter sends; Shift + Enter adds a new line.`
                : gt`${{ keys: sendKeyOptions.find((option) => option.value === sendKey)?.label ?? '' }} sends; Enter adds a new line.`
            }${touchFirst ? ' ' + gt`On the on-screen keyboard, Return adds a new line.` : ''}`}
            control={
              <Select
                value={sendKey}
                onValueChange={(value) => saveSendKey(value as SendKey)}
                items={sendKeyOptions}
              >
                <SelectTrigger
                  aria-label={gt`Send messages with`}
                  className={ROW_SELECT_TRIGGER}
                >
                  <SelectValue />
                </SelectTrigger>
                <SelectContent align="end" lang={language}>
                  {sendKeyOptions.map((option) => (
                    <SelectItem key={option.value} value={option.value}>
                      {option.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            }
          />
          <SettingsRow
            id={GENERAL_ANCHOR.composer}
            label="Rich text composer"
            description="Try the new message box. It shows bold, headings, lists and code as you type. Unsent messages stay when you switch."
            control={
              <Switch
                aria-label="Rich text composer"
                checked={composer === 'rich'}
                onCheckedChange={(on) =>
                  saveComposerChoice(on ? 'rich' : 'classic')
                }
              />
            }
          />
          {composer === 'rich' ? (
            <SettingsRow
              id={GENERAL_ANCHOR.skillPhrases}
              label="Skill phrases"
              description="The phrases you gave a skill light up as you type and take it along. Escape in the words takes it back. Phrases from a skill’s own file are only offered."
              control={
                <Switch
                  aria-label="Skill phrases"
                  checked={skillPhrasesOn}
                  onCheckedChange={saveSkillPhrasesOn}
                />
              }
            />
          ) : null}
          {composer === 'rich' && skillPhrasesOn ? (
            <SkillMeaningRow probe={realBackend} />
          ) : null}
          <SettingsRow
            id={GENERAL_ANCHOR.timeZone}
            label="Tell agents your time zone"
            description="This browser's time zone, a rough location, goes with your messages, so that the agent knows which day it is for you. When off, it goes by UTC."
            layout="inline"
            control={
              <Switch
                aria-label="Tell agents your time zone"
                checked={timeZoneTold}
                onCheckedChange={setTimeZoneTold}
              />
            }
          />
          <LinkBrowserRow />
          <FileLinksRow />
          <SettingsRow
            id={GENERAL_ANCHOR.openItems}
            label="Open pull requests and issues here"
            description="A click on one opens it beside the chat, where a service you are signed in at has it. Cmd or Ctrl and a click opens the website."
            layout="inline"
            control={
              <Switch
                aria-label="Open pull requests and issues here"
                checked={openItemsHere}
                onCheckedChange={(openItemsHere) =>
                  setOpenItems({ openItemsHere })
                }
              />
            }
          />
          <FollowUpRow />
          <ChatDetailRow />
          <SettingsRow
            id={GENERAL_ANCHOR.foldUpdates}
            label="Fold earlier updates"
            description="A short reply to a background event folds once a newer reply to the same observer or kind of event replaces it."
            layout="inline"
            control={
              <Switch
                aria-label="Fold earlier updates"
                checked={foldUpdates}
                onCheckedChange={saveFoldUpdates}
              />
            }
          />
        </SettingsList>
      </SettingsSection>

      {approvalGateAvailable ? (
        <SettingsSection
          id={GENERAL_ANCHOR.permissions}
          title={gt`Permissions`}
          description="The default mode and the allowlist apply to new chats: a chat with settings of its own keeps those. The other lists count in every chat."
        >
          <SettingsList>
            <SettingsRow
              id={GENERAL_ANCHOR.defaultMode}
              label={gt`Default mode`}
              description="Manual asks unless one of your rules allows the call. Auto also runs allowlisted functions. Both ask when a function's worker wants a person. Full still asks about what you list under Always ask me."
              meta={
                loaded ? null : loadError ? (
                  <span role="alert" className="text-destructive">
                    Not loaded: {loadError}
                  </span>
                ) : (
                  'Loading'
                )
              }
              control={
                loaded ? (
                  <Select
                    value={defaultMode}
                    onValueChange={(value) =>
                      handleModeChange(value as PermissionMode)
                    }
                    items={permissionOptions}
                  >
                    <SelectTrigger
                      aria-label={gt`Default permission mode`}
                      className={ROW_SELECT_TRIGGER}
                    >
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent align="end" lang={language}>
                      {permissionOptions.map((option) => (
                        <SelectItem key={option.value} value={option.value}>
                          {option.label}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                ) : loadError ? (
                  <Button
                    type="button"
                    variant="outline"
                    onClick={() => void loadDefaults()}
                  >
                    Try again
                  </Button>
                ) : null
              }
            />
            {/* Always on view: a chat switched to Auto from its composer
                runs this list too, whatever the default mode is. */}
            <SettingsRow
              id={GENERAL_ANCHOR.allowlist}
              label={gt`Auto-mode allowlist`}
              description={gt`Functions Auto mode runs without asking.`}
              meta={
                !loaded
                  ? loadError
                    ? gt`Not loaded`
                    : gt`Loading`
                  : allowlist.length === 0
                    ? gt`No functions selected`
                    : gt`${plural(
                        { count: allowlist.length },
                        {
                          one: part`${{ count: allowlist.length }} function selected`,
                          other: part`${{ count: allowlist.length }} functions selected`,
                        },
                      )}`
              }
              action={
                <Button
                  type="button"
                  variant="outline"
                  disabled={!loaded}
                  onClick={() => setAllowlistOpen(true)}
                >
                  <T>Manage</T>
                </Button>
              }
            />
            <GateListRows functions={functionEntries} />
          </SettingsList>
        </SettingsSection>
      ) : null}

      <FullModeConfirmDialog
        open={pendingFull}
        onOpenChange={setPendingFull}
        onConfirm={() => commitMode('full')}
        scope="default"
      />

      <AllowlistDialog
        open={allowlistOpen}
        onOpenChange={setAllowlistOpen}
        allowlist={allowlist}
        onAdd={addAllow}
        onRemove={removeAllow}
      />

      <SettingsSection id={GENERAL_ANCHOR.workspace} title={gt`Workspace`}>
        <SettingsList>
          <SettingsRow
            id={GENERAL_ANCHOR.newChat}
            label={gt`New chat opens`}
            description={gt`What the New chat button opens.`}
            control={
              <Select
                value={newChatMode}
                onValueChange={(value) => saveNewChatMode(value as NewChatMode)}
                items={newChatOptions}
              >
                <SelectTrigger
                  aria-label={gt`New chat opens`}
                  className={ROW_SELECT_TRIGGER}
                >
                  <SelectValue />
                </SelectTrigger>
                <SelectContent align="end" lang={language}>
                  {newChatOptions.map((option) => (
                    <SelectItem key={option.value} value={option.value}>
                      {option.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            }
          />
          <AskProjectRow />
          <SettingsRow
            id={GENERAL_ANCHOR.savedCopy}
            label="Last chats while connecting"
            description="Keeps the chat list and the end of your last ten chats in this browser, the chats as text and for up to 7 days, and shows them until the engine answers. Turning it off deletes that copy."
            layout="inline"
            control={
              <Switch
                aria-label="Last chats while connecting"
                checked={savedCopyOn}
                onCheckedChange={(on) => void setSavedCopyOn(on)}
              />
            }
          />
          <SettingsRow
            id={GENERAL_ANCHOR.tabLimit}
            label={gt`Tab limit`}
            description={gt`The most tabs you can have open.`}
            meta={gt`${plural(
              { count: tabLimit },
              {
                one: part`${{ count: tabLimit }} tab`,
                other: part`${{ count: tabLimit }} tabs`,
              },
            )}`}
            action={
              <Button
                variant="outline"
                nativeButton={false}
                render={<a href={TAB_LIMIT_CONFIG_HASH} />}
              >
                <T>Edit limit</T>
              </Button>
            }
          />
          <SettingsRow
            id={GENERAL_ANCHOR.shortcuts}
            label="Keyboard shortcuts"
            description="See every key of the ADE, and choose your own."
            action={
              <Button variant="outline" onClick={requestShortcutsDialog}>
                Change keys
              </Button>
            }
          />
        </SettingsList>
      </SettingsSection>

      <SettingsSection id={GENERAL_ANCHOR.providers} title={gt`Providers`}>
        <SettingsList>
          <SettingsRow
            id={GENERAL_ANCHOR.setup}
            label={gt`Setup`}
            description={gt`Connect a provider, add a decision model or take the tour.`}
            action={
              <Button
                variant="outline"
                onClick={() => {
                  onClose?.()
                  requestOnboardingWizard()
                }}
              >
                <T>Run setup</T>
              </Button>
            }
          />
          <SettingsRow
            id={GENERAL_ANCHOR.modelProviders}
            label={gt`Model providers`}
            description={gt`API keys and endpoints live in LLM Router.`}
            action={
              <Button
                variant="outline"
                nativeButton={false}
                render={<a href={HARNESS_CONFIG_HASH} />}
              >
                <T>Open LLM Router</T>
                <ArrowUpRight data-icon="inline-end" />
              </Button>
            }
          />
        </SettingsList>
      </SettingsSection>

      <SettingsSection
        id={GENERAL_ANCHOR.filesystem}
        title={gt`Filesystem access`}
        description={gt`Chats can always use their own folder. Other folders need access.`}
      >
        <SettingsList>
          <SettingsRow
            id={GENERAL_ANCHOR.permanentRoots}
            label={gt`Shared folders`}
            description={gt`Folders every chat can use.`}
            action={
              <Button
                variant="outline"
                nativeButton={false}
                render={<a href={SHELL_CONFIG_HASH} />}
              >
                <T>Open IDE</T>
                <ArrowUpRight data-icon="inline-end" />
              </Button>
            }
          />
        </SettingsList>
      </SettingsSection>
    </SettingsPageBody>
  )
}
