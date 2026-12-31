import { useDateTimeFormat } from '@iii-dev/console-ui/hooks'
import {
  AppWindow,
  Info,
  Link,
  PanelRight,
  PanelRightClose,
  Sidebar,
  TriangleAlert,
} from '@iii-workers/icons'
import {
  memo,
  type ReactNode,
  useCallback,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from 'react'
import { flushSync } from 'react-dom'
import { RunOnPicker } from '@/components/engine/RunOnPicker'
import { AgentSwitched } from '@/components/notices/AgentSwitched'
import { FilesystemAccessDialog } from '@/components/permissions/FilesystemAccessDialog'
import type { FilesystemAccessAction } from '@/components/permissions/FilesystemAccessPrompt'
import { PermissionModeNotice } from '@/components/permissions/PermissionModeNotice'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/shadcn/tooltip'
import { Button } from '@/components/ui/Button'
import { ConfirmDialog } from '@/components/ui/ConfirmDialog'
import { IconButton } from '@/components/ui/IconButton'
import { LiveRegion } from '@/components/ui/LiveRegion'
import { MiddleTruncatePath } from '@/components/ui/MiddleTruncatePath'
import { PageHeader } from '@/components/ui/PageChrome'
import { Pressable } from '@/components/ui/Pressable'
import { StatusDot } from '@/components/ui/StatusDot'
import { StatusPanel } from '@/components/ui/StatusPanel'
import { UNMOUNT_WHEN_LEFT } from '@/components/workspace/kept-workspaces'
import { useApprovalSettings } from '@/hooks/use-approval-settings'
import { useChatProjects } from '@/hooks/use-chat-projects'
import { useChatSettings } from '@/hooks/use-chat-settings'
import { useChatSkills } from '@/hooks/use-chat-skills'
import {
  useChatStarting,
  useFolderSetup,
  useMakingWorktree,
} from '@/hooks/use-chat-starting'
import { useClaudePermissionMode } from '@/hooks/use-claude-permission-mode'
import { useClockValue } from '@/hooks/use-clock-value'
import { useContextSnapshot } from '@/hooks/use-context-snapshot'
import {
  deriveTitle,
  harnessStartingModel,
  metadataFor,
  nothingSaid,
  uid,
} from '@/hooks/use-conversations'
import { useDeadlinePassed } from '@/hooks/use-deadline'
import { useFilesystemGrants } from '@/hooks/use-filesystem-grants'
import { useFunctionsCatalog } from '@/hooks/use-functions-catalog'
import { readHarnessModel } from '@/hooks/use-harness-models'
import {
  harnessComposerPlaceholder,
  isChatBlockedByHarness,
  isHarnessAvailable,
} from '@/hooks/use-harness-status'
import {
  type HeldBack,
  useGoingMessage,
  useHeldMessage,
} from '@/hooks/use-held-message'
import { setKeepsHistory, useKeepsHistory } from '@/hooks/use-keeps-history'
import { useLimitWaitEntry } from '@/hooks/use-limit-wait-entry'
import { useLimitWait } from '@/hooks/use-limit-waits'
import { useLinkedItems } from '@/hooks/use-linked-items'
import { useLiveAnnouncer } from '@/hooks/use-live-announcer'
import {
  DESKTOP_POINTER_QUERY,
  MOBILE_LAYOUT_QUERY,
  useMediaQuery,
  WIDE_HEADER_QUERY,
} from '@/hooks/use-media-query'
import { useModelPickerSource } from '@/hooks/use-model-picker-source'
import type { NewChatFacts } from '@/hooks/use-new-chat-rows'
import { useNewChatStart } from '@/hooks/use-new-chat-start'
import { useNextPrompt } from '@/hooks/use-next-prompt'
import { useProviderAccountsValue } from '@/hooks/use-provider-accounts-value'
import { useRelativeClock } from '@/hooks/use-relative-clock'
import { useResumedSetup } from '@/hooks/use-resumed-setup'
import { useSideChatParent } from '@/hooks/use-side-chat-parent'
import { useStableCallback } from '@/hooks/use-stable-callback'
import { useTurnAutocompact } from '@/hooks/use-turn-autocompact'
import { useUsageLimits } from '@/hooks/use-usage-limits'
import { useWorktreeBinding } from '@/hooks/use-worktree-binding'
import { useWorktreeEvents } from '@/hooks/use-worktree-events'
import { chatAccountOf } from '@/lib/account-limits'
import { type FirstMessage, rememberAsked } from '@/lib/asked-again'
import { expandAttachments } from '@/lib/attachments'
import {
  type DraftAttachmentChange,
  withLateFiles,
} from '@/lib/attachments/draft-attachments'
import {
  hydrateDraftAttachments,
  needsHydration,
} from '@/lib/attachments/draft-hydrate'
import { shiftOffsets } from '@/lib/attachments/placement'
import {
  type FileBlock,
  hasStorableAttachments,
  linkStoredAttachments,
  type UploadedAttachments,
  uploadAttachments,
} from '@/lib/attachments/store'
import {
  SECTION_LABEL as AUTOCOMPACT_LABEL,
  chipText as autocompactChipText,
  conversationAutocompact,
  effectiveTokens,
  sideChatParentId,
} from '@/lib/autocompact'
import type { ChatBackend } from '@/lib/backend'
import { approvalBelongsToConversationTree } from '@/lib/backend/approval-events-live'
import { approveAlways } from '@/lib/backend/approval-settings'
import {
  CLAUDE_CODE_PROVIDER,
  parseAccountsError,
  refreshClaudeAccounts,
  retryTurn,
  setConversationAccount,
  setGlobalAccount,
  useClaudeAccounts,
} from '@/lib/backend/claude-accounts'
import { contextItemCount, useContextItems } from '@/lib/backend/context-items'
import { harnessForks } from '@/lib/backend/fork-chat'
import {
  ATTACHMENTS_ONLY,
  getTurnStatus,
  type HarnessImageBlock,
  predictedUserEntryId,
} from '@/lib/backend/harness-send'
import {
  mergeFiredObservers,
  type SessionObserverInfo,
} from '@/lib/backend/observers'
import {
  assignProject,
  NO_PROJECT,
  projectOf,
  tildePath,
} from '@/lib/backend/projects'
import {
  type SessionObserverLoader,
  startSessionObserverLoader,
} from '@/lib/backend/session-observer-loader'
import { harnessHoldsTurn } from '@/lib/backend/turn-held'
import type {
  ApprovalStreamEvent,
  CompactResult,
  ContextUsageReport,
} from '@/lib/backend/types'
import {
  dismissBackgroundNotice,
  noticeBackgroundStart,
} from '@/lib/background-notices'
import { carryChat } from '@/lib/carry-draft'
import { parseCatalogModelKey } from '@/lib/catalog-model-key'
import { useChangesAfterTurn } from '@/lib/changes-after-turn'
import {
  isWaitingOnAnswer,
  isWaitingOnObserver,
  WAITING_ON_ANSWER_LABEL,
} from '@/lib/chat-activity'
import {
  dismissedPullRequests,
  findSideChat,
  isSummaryPrompt,
  SIDE_CHAT_LOCK_HINT,
  SIDE_CHAT_QUOTES_KEY,
  type SideChatMark,
  SideChatMarksContext,
  type SideChatQuote,
  SideChatQuotesContext,
  SideChatRepliesContext,
  selectionQuote,
  sideChatConsults,
  sideChatMessages,
  sideChatOf,
  sideChatQuote,
  sideChatQuotes,
  sideChatRows,
  splitQuotedMessage,
  useQuoteHighlights,
} from '@/lib/chat-aside'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import { chooseSetup } from '@/lib/chat-folder-setup'
import { handoffMessage, summarizeForHandoff } from '@/lib/chat-handoff'
import {
  chatLink,
  LinkedChatContext,
  leaveMessageAddress,
} from '@/lib/chat-link'
import { chatBeside, chatOrder } from '@/lib/chat-order'
import {
  asItsChat,
  claudeCodePermissions,
  NO_APPROVAL_WORKER,
  projectDecides,
  settingSkips,
} from '@/lib/chat-permissions'
import {
  hasFindRequest,
  onFindRequest,
  takeFindRequest,
} from '@/lib/chat-requests'
import { beginChatSend, type HeldSend } from '@/lib/chat-sends'
import {
  beginChatStart,
  type ChatStart,
  chatStarted,
  isChatStarting,
  startNewChat,
  stopChatStart,
} from '@/lib/chat-start'
import {
  ComposerMayFocus,
  useChatWindowEntry,
} from '@/lib/chat-windows-context'
import { useChatOnScreen } from '@/lib/chats-on-screen'
import { ACCOUNT_ROW_LABEL, globalRefusal } from '@/lib/claude-accounts-words'
import { copyTextToClipboard } from '@/lib/clipboard'
import { useComposerChoice } from '@/lib/composer-choice'
import {
  claimDraftSend,
  draftSendIsMessage,
  requestComposerFocus,
} from '@/lib/composer-insert'
import {
  hasOpenComposer,
  onComposerRefill,
  refillComposers,
} from '@/lib/composer-refill'
import { useHiddenSections } from '@/lib/context-groups'
import {
  chatAccountResolution,
  lockedAccountOf,
  type TurnAccountRef,
} from '@/lib/conversation-account'
import {
  effectiveModel as effectiveModelOf,
  effectiveProvider,
} from '@/lib/conversation-provider'
import { useConversationsCtxOptional } from '@/lib/conversations-context'
import { onDraftReplaced, useDraftUnclear } from '@/lib/draft-replaced'
import { syncEditorWorkspace } from '@/lib/editor-sync'
import {
  CONNECTION_LOST,
  isConnectionLost,
  onEngineReturned,
} from '@/lib/engine-return'
import { errorCode, errText } from '@/lib/errors'
import { exportChat } from '@/lib/export-chat'
import type { FileMentionRef } from '@/lib/file-mention-token'
import { expandFileMentions, parseFileMentions } from '@/lib/file-mentions'
import { ChatFileNavigation, openChatFile } from '@/lib/file-navigation'
import { createWorkspaceFileSearch } from '@/lib/file-search'
import { shouldShowFolderRow } from '@/lib/folder-row'
import { loadFollowUp, useFollowUp, waitsForTurn } from '@/lib/follow-up'
import { formatStopReason } from '@/lib/format-stop-reason'
import {
  armFreshSession,
  type SendInOrder,
  saidSinceFresh,
  sendInOrder,
  useFreshSession,
} from '@/lib/fresh-session'
import {
  changeGoal,
  describeGoal,
  type GoalWord,
  goalOf,
  NOBODY_CHECKS,
} from '@/lib/goal'
import {
  ALL_HARNESS_CAPABILITIES,
  BUILT_IN_CATALOG,
  compactIsCommand,
  conversationHarnessId,
  DEFAULT_HARNESS_ID,
  harnessEntry,
  harnessPickable,
  harnessStateLabel,
  harnessSwitchBlock,
  refreshHarnessCatalog,
  useHarnessCatalog,
} from '@/lib/harnesses'
import {
  holdMessage,
  holdOn,
  holdSent,
  releaseMessage,
  returnMessage,
  takeWhole,
} from '@/lib/held-message'
import {
  compactsBeforeSend,
  offerCompactionAt,
  parseIdleCompaction,
} from '@/lib/idle-compaction'
import { getIiiClient } from '@/lib/iii-client'
import { isShown } from '@/lib/is-shown'
import { bindingMatchesEvent } from '@/lib/keybindings/bindings'
import { matchesKeybinding } from '@/lib/keybindings/registry'
import {
  dismissLimit,
  lastTurnFailure,
  limitCardModel,
  limitDismissed,
  limitStands,
} from '@/lib/limit-card'
import { linkedExtra, linkHolder } from '@/lib/linked-items'
import { tellListFailure } from '@/lib/list-failure'
import { useMentionProviderRefresh } from '@/lib/mentions/providers'
import { splitMessageBlocks } from '@/lib/message-blocks'
import { createModelTroubles } from '@/lib/model-trouble'
import {
  type ProviderListEntry,
  preferredStartingModel,
} from '@/lib/models-catalog'
import { chatInFolderOf } from '@/lib/new-chat-draft'
import { parseNextPromptSetting } from '@/lib/next-prompt'
import {
  onboardingWizardAvailable,
  requestOnboardingWizard,
} from '@/lib/onboarding/open'
import { useOpenChat } from '@/lib/open-chats'
import {
  forgetEdit,
  type Kept,
  keepEdit,
  keepMessage,
  nothingKept,
} from '@/lib/outbox'
import { canAskForSecrets } from '@/lib/pasted-keys/card'
import { projectOfChat } from '@/lib/project-clones'
import { canChangeProjectFolder } from '@/lib/project-folder'
import { promptWordsOf } from '@/lib/prompt-words'
import { ProviderAccountsProvider } from '@/lib/provider-accounts'
import { createPullRequestSearch } from '@/lib/pull-request-search'
import { appendTask } from '@/lib/pull-request-task'
import { holdReload } from '@/lib/reload-hold'
import { withScreenWakeLock } from '@/lib/screen-wake-lock'
import { useSendKey } from '@/lib/send-key'
import { newAutoFixMessageId, newMessageId } from '@/lib/session-id'
import { belongsToEntry, isCallSettled } from '@/lib/sessions/entry-mapper'
import {
  callKey,
  placeOfWaitingCall,
  rowsNoLongerHeld,
} from '@/lib/sessions/held-calls'
import { heldCall } from '@/lib/sessions/stored-records'
import { withoutRepeatedStops } from '@/lib/sessions/turn-stopped'
import {
  askSeveral,
  setSeveralModels,
  useSeveralModels,
  withOwn,
} from '@/lib/several-models'
import { hideAddedSharedIn } from '@/lib/shared-in'
import { CLAUDE_CODE_HARNESS_ID } from '@/lib/skip-permissions'
import {
  CLEAR_COMMAND,
  COMPACT_COMMAND,
  expandSlashInvocations,
  FORK_ENTRY,
  isClearCommand,
  loadedSkillIds,
  parseCompactCommand,
  parseForkCommand,
  slashChip,
} from '@/lib/slash-commands'
import {
  type BackgroundStart,
  startInBackground,
} from '@/lib/start-in-background'
import { startedByChat, startedByLine } from '@/lib/started-by'
import {
  loadLastModel,
  loadNewChatNoProject,
  saveNewChatNoProject,
  subscribeLastModel,
} from '@/lib/storage'
import { onThinkingLevelChangeRequest } from '@/lib/thinking-level-request'
import {
  CHAT_FOCUS_DROP_GRACE_MS,
  clearChatMessageFocus,
  shouldDropChatFocus,
  useChatMessageFocus,
} from '@/lib/trace-links'
import {
  entryAnchorMessageId,
  turnAnchorMessageId,
  turnFirstEntryId,
} from '@/lib/turn-anchor'
import { KICKOFF_FAILED_PREFIX, SEND_FAILED_CODE } from '@/lib/turn-failure'
import {
  useExtComposerActions,
  useExtComposerControls,
  useExtMessageBlockRenderers,
  useExtSessionChips,
  useExtSessionTurnSummaries,
} from '@/lib/ui-slots'
import { isNameOnly, withBytes } from '@/lib/unsent-files'
import { cn } from '@/lib/utils'
import { VOICE_ACTION_ID } from '@/lib/voice-setup'
import {
  keepWaitingText,
  keptOverReload,
  takeWaitingText,
} from '@/lib/waiting-text'
import { leadingCommand } from '@/lib/worker-commands'
import {
  activateWorkingDir,
  errMsg,
  fetchDefaultWorkingDir,
  fetchNewChatWorkingDir,
  isInvalidWorkspace,
  validateWorkspaceDir,
  workingDirScopeNotice,
} from '@/lib/working-dir'
import { onWorkingDirectoryChangeRequest } from '@/lib/working-directory-request'
import {
  consoleClaimFor,
  recordConsoleClaim,
  releaseConsoleClaimIfAny,
} from '@/lib/worktree-claims'
import { restorableBranch, restoreWorktree } from '@/lib/worktree-restore'
import {
  claimWorktree,
  formatLandBlockedNotice,
  formatLandedNotice,
  type WorktreeInfo,
  type WorktreeLandBlockedEvent,
  type WorktreeLandedEvent,
} from '@/lib/worktrees'
import {
  type AgentProfileSnapshot,
  type AssistantMessage,
  type Attachment,
  type Conversation,
  DEFAULT_SPEED,
  DEFAULT_THINKING_LEVEL,
  type FunctionCallMessage,
  type Message,
  type MessagePatch,
  type ModelId,
  type ModelOption,
  type ObserverFiredData,
  type ObserverWaiting,
  type SpeedLevel,
  type SystemMessage,
  type ThinkingLevel,
  type ThoughtMessage,
  type UserMessage,
  type WorkingDirScope,
} from '@/types/chat'
import type {
  ComposerControlProps,
  ComposerControlRegistration,
  PageCommandsApi,
} from '@/types/injectable-ui'
import { AccountDot } from './AccountCard'
import { ActiveSubagentChips } from './ActiveSubagentChips'
import {
  AgentProfilePicker,
  type AgentProfilePickerProps,
} from './AgentProfilePicker'
import { collectSubagentDescendants, subagentName } from './active-subagents'
import { DEFAULT_AGENT_ID, idleComposerPlaceholder } from './agent-defaults'
import {
  pickForAgent,
  pillOptions,
  withAgentValues,
} from './agent-options/pill-options'
import {
  optionChanges,
  useAgentOptions,
} from './agent-options/use-agent-options'
import {
  keepsOptions as agentKeeps,
  useKeepsOptions,
} from './agent-options/use-keeps-options'
import {
  actionRequiredText,
  approvedAlwaysText,
  filesystemDecisionText,
} from './approval-announcements'
import { backgroundHarness } from './background/background-items'
import {
  BackgroundStoreContext,
  useBackgroundStore,
} from './background/background-store'
import { ConversationBackground } from './background/ConversationBackground'
import { useShowBackgroundCall } from './background/use-show-background-call'
import {
  type AsideRequest,
  type AsideTab,
  ChatAside,
  CONTEXT_PANE_SHORTCUT,
  QuoteChip,
  SelectionToolbar,
} from './ChatAside'
import type { ChatFolderChoice } from './ChatContextPanel'
import { ChatPageButtons } from './ChatPageButtons'
import { ContextUsage } from './ContextUsage'
import {
  ConversationDetailsDialog,
  type ConversationDetailsSection,
} from './ConversationDetailsDialog'
import { isCaretAtStart } from './caret-at-start'
import { isSessionSubmitBlockedByHydration } from './chat-submit-blocking'
import { ChecklistDock, ChecklistStatus } from './checklist/ChecklistDock'
import { checklistRefreshKey, checklistShown } from './checklist/checklist'
import { useChecklist } from './checklist/use-checklist'
import { requestClaudeAccountsDialog } from './claude-accounts-dialog-request'
import { ChatComposer } from './composer/ChatComposer'
import type {
  ComposerHost,
  ComposerSentHost,
  ComposerSubmitPayload,
  HeldDropReason,
} from './composer/host'
import { sentPrompts } from './composer/tiptap/prompt-history'
import { composerControlNodes } from './composer/worker-controls'
import { bindComposerHandoff } from './composer-handoff'
import { FolderSetupCard } from './FolderSetupCard'
import { FollowLinkedChecks } from './FollowLinkedChecks'
import { FreshSessionBanner } from './FreshSession'
import { ChatFindBar } from './find/ChatFindBar'
import { entriesInView } from './find/spots'
import { useChatFind } from './find/use-chat-find'
import type { ReturnFromFind } from './find/use-find-marks'
import type { FolderRequest } from './folder-request'
import { ForkedFrom } from './fork/ForkRows'
import { ForkContext } from './fork/fork-links'
import { FORK_BUSY, forkCommandPending, takeLeftFork } from './fork/fork-runs'
import { useForkChat } from './fork/use-fork-chat'
import { GoalLine } from './GoalLine'
import { GoBackContext, useGoBack } from './go-back'
import { HarnessMark } from './HarnessMark'
import { ComposerHarnessNotice, isFirstMessageTo } from './HarnessNotice'
import { ChatHeader } from './header/ChatHeader'
import type { ChatTitleActions } from './header/title-actions'
import {
  canGoNow,
  editableRows,
  editsInPlace,
  queuedStripRows,
  sentNowNotice,
} from './held-queue'
import { JUDGE_CONTROL_ID, JudgeSetupPill } from './JudgeSetupPill'
import { bound, knownEqual, made } from './kept-row'
import {
  askWhetherArrived,
  cameBack,
  composerEmptied,
  editWentToDraft,
} from './kept-sends'
import { LimitCard } from './LimitCard'
import { LimitContexts } from './LimitContexts'
import {
  subagentTick,
  useRelatedChatCount,
} from './lineage/use-related-chat-count'
import { LinkedItemsContext } from './linked-item-look'
import { MessageList, resolveEmptyState } from './MessageList'
import { MissingFolderNotice } from './MissingFolderNotice'
import { optionDescriptorsOf } from './model-picker/lib/iii-models'
import { turnEffort, turnModelOptions } from './model-picker/lib/turn-options'
import type { ProviderOptionSelection } from './model-picker/lib/types'
import type { HarnessChoice } from './model-picker/types'
import { formatModelLabel } from './model-picker-presentation'
import type { NewChatDraft } from './NewChatDialog'
import { NewChatRows } from './NewChatRows'
import { OpenFolderPicker } from './OpenFolderPicker'
import { OpenInEditorControl, useOpenInEditorCommand } from './OpenInEditor'
import { beginSend, openSends } from './open-sends'
import { QuestionNotice } from './QuestionNotice'
import { QueuedStrip } from './QueuedStrip'
import type { OffscreenQuestions, QuestionJumps } from './question-jump'
import { type MessageAddition, messageWith } from './questions/message-draft'
import { messageWouldAnswer, showOpenQuestion } from './questions/question-gate'
import { useComposerQuestions } from './questions/use-composer-questions'
import { isPersonQueuedRow } from './queued-strip'
import { ReadOnlyNote } from './ReadOnlyNote'
import { RegisteredObserverStatusProvider } from './RegisteredObserverStatus'
import { type ReplyHarness, ReplyHarnessContext } from './reply-harness'
import type { SavedEnd } from './SavedChat'
import { SettlesWhen } from './SettlesWhen'
import { SharedInStrip } from './SharedInStrip'
import { withSentInPlace } from './sent-messages'
import { effectiveSpeed, speedOptionsFor } from './speed'
import { SteerMarksContext, useOncePerRun, useSteerMarks } from './steer-mark'
import {
  beginStop,
  endStop,
  isStopGoingOut,
  onStopGoingOut,
} from './stop-going-out'
import {
  draftWithPulledBack,
  filesWithPulledBack,
  missingFromComposer,
  pullBackQueued,
  pulledBackNotice,
  QUEUE_NOT_CHECKED,
  QUEUE_NOT_HELD,
  type QueuedRow,
  unsureNotice,
} from './stop-queued'
import {
  agentIdForSend,
  DEFAULT_SYSTEM_PROMPT_STATE,
  selectionForSend,
  skillSelectionForSend,
  turnEstablishedFrom,
} from './system-prompt-selection'
import type { StepToTurn } from './TranscriptMinimap'
import { deriveTurnVisualState } from './turn-visual-state'
import { UsageLimitsPanel } from './UsageLimitsPanel'
import { useAnnounceReply } from './use-announce-reply'
import { useArrivedModel } from './use-arrived-chat'
import {
  type AwaitingQuestion,
  useAwaitingQuestions,
} from './use-awaiting-questions'
import { useChatCommands } from './use-chat-commands'
import { useDraftOnReturn } from './use-draft-on-return'
import { useDropJump } from './use-drop-jump'
import { type HarnessPick, useHarnessSwitch } from './use-harness-switch'
import { useHeldCalls, withHeldCalls } from './use-held-calls'
import { useHeldQueue } from './use-held-queue'
import {
  missingFromDraft,
  useKeptEdit,
  useKeptMessages,
} from './use-kept-messages'
import { useLoadReadingPlace } from './use-load-reading-place'
import type { StepToMessage } from './use-message-steps'
import { useModelSwitch } from './use-model-switch'
import {
  type KeptReason,
  type QueuedEditPayload,
  useQueuedEdits,
} from './use-queued-edits'
import { useResume } from './use-resume'
import { stopPutsTextBack } from './use-stop-landed'
import { useProjectCloneBanner } from './useProjectCloneBanner'
import { VoiceSetupMic } from './VoiceSetupMic'
import { WelcomeHandoff } from './WelcomeHandoff'
import { useWaiting } from './waiting/use-waiting'
import { WaitingRow, waitingSummary } from './waiting/WaitingRow'

/**
 * Order the header's injected chips deterministically. The registry appends
 * in registration order, which is worker-CONNECT order — so without this the
 * bar reshuffles itself between restarts. `context` leads (it is the widest
 * and the most-read), the rest sort by id.
 */
const ignoreStart = () => {}

function compareChips(a: { id: string }, b: { id: string }): number {
  if (a.id === b.id) return 0
  if (a.id === 'context') return -1
  if (b.id === 'context') return 1
  return a.id < b.id ? -1 : 1
}

/** It shows nothing of a reply, so it isn't drawn while one is written. */
const KeptComposer = memo(ChatComposer, knownEqual)

function agentPickerFor(
  id: string,
  props: AgentProfilePickerProps,
  dialog: ReactNode,
  controls: ReactNode,
) {
  return (inMenu?: AgentProfilePickerProps['inMenu']) => (
    <>
      <AgentProfilePicker key={id} {...props} inMenu={inMenu} />
      {dialog}
      {controls}
    </>
  )
}

function isAbortError(err: unknown): boolean {
  return (
    err instanceof DOMException &&
    (err.name === 'AbortError' || err.code === DOMException.ABORT_ERR)
  )
}

/** A skill's `/skill:<id>` goes with the message; any other leading word may be
 *  a command, which only the open chat can look up. */
function startsWithCommand(text: string): boolean {
  const leading = leadingCommand(text)?.word
  return leading !== undefined && !leading.startsWith('/skill:')
}

/** As with a send from an open chat: files upload before it goes out. */
const startAwake = withScreenWakeLock(startInBackground)
const askSeveralAwake = withScreenWakeLock(askSeveral)

function makeSystemNotice(
  content: string,
  tone: 'info' | 'warn' | 'error' = 'info',
): SystemMessage {
  return { id: uid(), role: 'system', content, tone, createdAt: Date.now() }
}

/** The scope-change row: the plain sentence plus the structured before/after. */
function makeWorkingDirNotice(scope: WorkingDirScope): SystemMessage {
  const notice = workingDirScopeNotice(scope)
  return {
    ...makeSystemNotice(notice.content),
    kind: 'working-dir',
    scope: notice.scope,
  }
}

function formatCompactResult(result: CompactResult): string {
  switch (result.status) {
    case 'ok':
      return `compacted — ${result.tokensBefore.toLocaleString()} tokens summarised${
        result.autoContinued ? ' (continued)' : ''
      }`
    case 'busy':
      return 'compact: this conversation is already being compacted — try again when it finishes'
    case 'overflow':
      return `compact failed: ${result.message}`
    case 'empty':
      return 'compact: session is too small to summarise — try again after a few more turns'
    case 'error':
      return `compact failed: ${result.message}`
  }
}

function compactResultTone(result: CompactResult): 'info' | 'warn' | 'error' {
  if (result.status === 'ok') return 'info'
  if (result.status === 'error') return 'error'
  return 'warn'
}

interface ChatViewProps {
  conversation: Conversation
  backend: ChatBackend
  modelOptions: ModelOption[]
  catalogLoading?: boolean
  density?: 'route' | 'dock'
  /** False while its pane is mounted behind another one. */
  visible?: boolean
  titleActions?: ChatTitleActions
  /** The chat's title, the header's label ('Chat' when absent). */
  panelTitle?: string
  /** What the list says of this chat, on a line above the composer. */
  statusLine?: ReactNode
  /** Close the hosting pane — the header's standard ✕ when present. */
  onRequestClose?: () => void
  /** The pane's command registrar: chat's keys and palette rows. */
  commands?: PageCommandsApi
  /**
   * Drill-out affordance for narrow (one-pane-at-a-time) hosts: when
   * set, the header renders a ← back button returning to the session
   * list and the chrome tightens to the compact (dock) padding.
   */
  onBack?: () => void
  onUpdateModel: (id: string, model: ModelId) => void
  onUpdateThinkingLevel: (id: string, level: ThinkingLevel) => void
  /** Persist the chat's inference speed; absent hides the Speed switch. */
  onUpdateSpeed?: (id: string, speed: SpeedLevel) => void
  onUpdateWorkingDir: (
    id: string,
    dir: string | null,
    opts?: { remember?: boolean; keep?: boolean; ownWorktree?: boolean },
  ) => void
  /**
   * Open a new chat in this pane from the given choices and send its text
   * as the first message once it can: how another agent profile is picked
   * in a chat that has started (the text is a summary of this one). Absent,
   * a started chat's profile cannot be changed.
   */
  onStartNewChat?: (draft: NewChatDraft) => void
  /** The same, left in the new chat's composer for the person to send. */
  onOpenNewChat?: (draft: NewChatDraft) => void
  /** Start a chat in this folder: the project in the header's breadcrumb. */
  onCreateInProject?: (folder: string) => void
  /** Ask to delete a chat, this one or its parent, from the header's menus. */
  onRemove?: (id: string) => void
  /** The pane is pinned to this chat, so its parent may show beside it. */
  pinned?: boolean
  /** Go on in chat `next`, or without one in another new chat with this one's
      choices, its message sent. */
  onOpenNextChat?: (from: Conversation, next?: string | null) => void
  /** The chats a live observer will report to: the list's own marks. */
  observerWaiting?: ReadonlyMap<string, ObserverWaiting>
  onAppendMessage: (id: string, message: Message) => void
  onPatchMessage: (
    id: string,
    messageId: string,
    patch: MessagePatch | ((message: Message) => MessagePatch),
  ) => void
  onCompactConversation: (id: string, marker: Message) => void
  /**
   * Render as a side chat inside another chat's side panel: no page header,
   * no folder or memory controls, a transcript that starts at `since` (the
   * fork copied everything before it) with `empty` shown until it has
   * messages, and a composer that ignores inserts meant for the main chat
   * and takes the caret only when `autoFocus` asks for it.
   */
  side?: {
    since: number
    /** The fork's copy of the entry it was cut at: messages after it are the side chat's. */
    fromEntry?: string | null
    empty: ReactNode
    autoFocus?: boolean
    /** The quote waiting in the composer: sent as a blockquote ahead of the question. */
    quote?: SideChatQuote | null
    onRemoveQuote?: () => void
    onQuoteSent?: (quote: SideChatQuote) => void
    /** Quotes this side chat sent: cards in its transcript, and the way back. */
    quotes?: readonly SideChatQuote[]
    onJumpToQuote?: (quote: SideChatQuote) => void
    /** On a phone: the one-row composer and a one-line quote. */
    compact?: boolean
    /**
     * An engine side chat (chat-projects §2.3.2): the model label with a
     * lock instead of the picker, and sends that name no model or option
     * (the harness runs the side chat on its lock).
     */
    locked?: { label: string; model?: string } | null
    /** The composer's idle placeholder ("Ask aside…"). */
    placeholder?: string
    /** A quiet line above the composer: model, effort and account. */
    metaLine?: string | null
    /** Entry ids of the summary replies, drawn as summary cards. */
    summaries?: readonly string[]
    /** "Bring back" on every reply: the text goes to the conversation's composer. */
    onBringBack?: (text: string) => void
    /** "Bring back", or "Bring back to <title>" on a phone. */
    bringBackLabel?: string
  }
  /** The pane edge the side panel hugs: opposite the conversation list. */
  asideSide?: 'left' | 'right'
  /** False for a chat that opens by itself while somebody writes elsewhere. */
  takesCaret?: boolean
  /** Somebody has written, attached or sent something here. */
  onUsed?: () => void
  /** The chat's end from the last visit, to read while it loads. */
  savedEnd?: SavedEnd | null
  /**
   * For an empty new chat of somebody who has used iii: what the rows under
   * the box are made of. `null` while that isn't known; absent for somebody
   * new, who gets the first steps.
   */
  newChatFacts?: NewChatFacts | null
  onOpenChat?: (id: string) => void
}

/**
 * A draft without what the editor may write differently when nobody typed: the
 * marks that begin a line, those around words, escapes and spaces.
 */
const withoutMarks = (markdown: string) =>
  markdown
    .replace(/^[\s>]*(?:(?:[-*+]|\d+[.)]|#+)\s)?/gm, '')
    .replace(/[\s\\`*_~]+/g, '')

/** The Judge row while no judge worker's picker is registered. */
const JUDGE_SETUP_CONTROL: ComposerControlRegistration = {
  id: 'judge-setup',
  label: 'Decision model',
  render: ({ locked }: ComposerControlProps) => (
    <JudgeSetupPill disabled={locked} />
  ),
}

/** The picker's list while another harness's list is being read. */
const NO_MODELS: ModelOption[] = []
const NO_CONVERSATIONS: readonly Conversation[] = []
const NO_PROVIDERS: ProviderListEntry[] = []
const NO_SEAT = () => {}

/**
 * The Stops of each chat so far: a send compares the count before and after
 * it waits, also when the person left the chat and came back meanwhile.
 */
const stops = new Map<string, number>()
/** Presses on a chat's goal in any of its views: the last one counts. */
const goalPresses = new Map<string, number>()

/**
 * Queued messages the person is removing, by entry id, until the harness has
 * answered. Not per view: a Stop in another one must not take them back.
 */
const removals = new Map<string, Promise<unknown>>()

/**
 * The chats whose draft was written while a turn ran, or came back from its
 * queue: it is a word for that work, also when the turn ends just before it
 * is sent, and when the person looks into another chat meanwhile.
 */
const turnDrafts = new Set<string>()

/** How long a Stop waits for a queue the console has not read. */
const STOP_READS_QUEUE_MS = 2_000
/** How long it waits for the draft to be saved. */
const STOP_SAVES_DRAFT_MS = 2_000
/** So long what is written during a Stop waits for the harness's answer to it. */
const STOP_ANSWERS_MS = 30_000
/** A save that failed is made again after this long, so many times. */
const SAVE_AGAIN_MS = 500
const SAVE_TRIES = 30
const EDIT_UNSURE =
  'Your edit may have been saved. It is in the composer too: look before you send it.'
const NOTHING_TO_EDIT: readonly { id: string }[] = []
/** What is typed into a queued message is kept once the keys rest for this long. */
const KEEP_EDIT_AFTER_MS = 250

/**
 * The composer clears itself right after it hands a message over. One turned
 * away at once waits for that, or it would be cleared with the draft it is
 * put back into.
 */
const composerCleared = () => Promise.resolve()

/**
 * Messages that came back to the composer, by entry id, so none does twice:
 * a Stop and a failed send can both bring one back, from two views of a chat.
 */
const backInComposer = new Set<string>()

/**
 * Messages shown as waiting whose files still upload, by entry id: a Stop
 * leaves them to their send, which gives them back itself.
 */
const preparingSends = new Set<string>()

/** Sends to the queue that have no answer yet, by entry id. */
const queueingSends = new Map<string, Promise<unknown>>()
/** Queued messages that used up a "Keep": taken back, they bring it back. */
const keptInQueue = new Set<string>()

/** The harness answered this send, or did not within three seconds. */
const answered = (send: Promise<unknown> | undefined) =>
  send &&
  Promise.race([
    send.catch(() => {}),
    new Promise((resolve) => setTimeout(resolve, 3_000)),
  ])

/**
 * What was put back of messages that may have arrived, by entry id. One that
 * did can wait in the queue: a Stop that takes it out brings back what the
 * person has deleted of this copy by then.
 */
const unsureCopies = new Map<
  string,
  QueuedRow & { attachments: Attachment[] }
>()

function rememberUnsure(row: QueuedRow & { attachments?: Attachment[] }): void {
  unsureCopies.set(row.id, {
    id: row.id,
    text: row.text,
    // Deleting a file from the draft deletes what was stored of it.
    attachments: (row.attachments ?? []).map(({ attachmentId, ...a }) =>
      a.file ? a : { ...a, attachmentId },
    ),
  })
}

/** A chat whose messages are all here. */
const NO_HISTORY = { hasMore: false }
/** One whose messages are on their way. */
const OPENING = { hasMore: false, opening: true }

/** Coordinate a conversation's composer, transcript and file navigation using its own workspace. */
export function ChatView({
  conversation,
  backend,
  modelOptions: contextModelOptions,
  catalogLoading: contextCatalogLoading,
  density = 'route',
  visible = true,
  panelTitle,
  titleActions,
  statusLine,
  onRequestClose,
  commands,
  onBack,
  onUpdateModel,
  onUpdateThinkingLevel,
  onUpdateSpeed,
  onUpdateWorkingDir,
  onStartNewChat,
  onOpenNewChat,
  onCreateInProject,
  onRemove,
  pinned = false,
  onOpenNextChat,
  observerWaiting,
  onAppendMessage,
  onPatchMessage,
  onCompactConversation,
  side,
  asideSide = 'right',
  takesCaret = true,
  onUsed,
  savedEnd,
  newChatFacts,
  onOpenChat,
}: ChatViewProps) {
  useOpenChat(conversation.id)
  const readOnly = conversation.sessionMetadata?.read_only === true
  /** The first send is storing the chat: until it is, it isn't streaming. */
  const windowEntry = useChatWindowEntry(side ? null : conversation)
  // Beside the title in the header: read-only, or a non-default agent.
  const headerAside = readOnly
    ? 'Read-only'
    : conversation.agentProfile &&
        conversation.agentProfile.id !== DEFAULT_AGENT_ID
      ? conversation.agentProfile.name
      : null
  const imported =
    typeof conversation.sessionMetadata?.external_source === 'string'
  const [importedTurnEstablished, setImportedTurnEstablished] = useState<
    boolean | null
  >(backend.id === 'real' ? null : false)
  const [importTurnError, setImportTurnError] = useState<string | null>(null)
  // The profile picked in a started chat, while the new-chat offer is open.
  const [handoffProfile, setHandoffProfile] =
    useState<AgentProfileSnapshot | null>(null)
  const [importCheck, setImportCheck] = useState(0)
  const checkingImportedTurn =
    imported && !readOnly && importedTurnEstablished === null
  const importNeedsSetup =
    imported &&
    importedTurnEstablished === false &&
    (!conversation.model || !conversation.workingDir)
  // An imported history with no ADE turn yet is a fresh session as far as
  // the pickers are concerned: its messages came from elsewhere, so they
  // must not lock the model and agent the reader is being asked to choose.
  const importedAwaitingSetup = imported && importedTurnEstablished === false
  // This chat's composer on the insert bus: its own palette row focuses it,
  // not whichever chat beside it was used last.
  const composerId = useId()
  const composerChoice = useComposerChoice()
  const viewRef = useRef<HTMLElement>(null)
  const stepRef = useRef<StepToMessage>(null)
  const turnStepRef = useRef<StepToTurn>(null)
  const followEndRef = useRef<() => void>(null)
  // What the person sends here is where they want to be from then on.
  const [sentHere, setSentHere] = useState(0)
  useChatOnScreen(conversation.id, viewRef)
  const [isStreaming, setIsStreaming] = useState(false)
  // Pre-content phase of this tab's in-flight send, for the thinking
  // waiting indicator detail: submit → harness::send ack → turn-started.
  // Null once content streams (or for turns this tab didn't start).
  const [turnPhase, setTurnPhase] = useState<
    'sending' | 'accepted' | 'merged' | 'started' | null
  >(null)
  const thinkingLevel = conversation.thinkingLevel ?? DEFAULT_THINKING_LEVEL
  const [modelPickerOpenRequest, setModelPickerOpenRequest] = useState<
    number | undefined
  >(undefined)
  const [chatOptionsRequest, setChatOptionsRequest] = useState<number>()
  const handleOpenModelPicker = useCallback(() => {
    if (readOnly) return
    setModelPickerOpenRequest((current) => (current ?? 0) + 1)
  }, [readOnly])
  /* With no model yet, setup does the whole job — find a signed-in CLI or a
 key on this machine, add the worker, store the key — where the picker
 can only list providers. The picker stays the fallback. */
  const handleConfigureProvider = useCallback(() => {
    if (onboardingWizardAvailable()) requestOnboardingWizard('models')
    else handleOpenModelPicker()
  }, [handleOpenModelPicker])
  /* An agent profile that pins the model locks model, effort and speed: the
     picker opens to look, and says this. */
  const modelLocked = Boolean(conversation.agentProfile?.model)
  const profileLock = modelLocked
    ? `The agent profile “${conversation.agentProfile?.name}” sets the model and effort for this chat.${conversation.draft ? ' Choose another agent to change them.' : ''}`
    : null
  const handleThinkingLevelChange = useCallback(
    (next: ThinkingLevel) => onUpdateThinkingLevel(conversation.id, next),
    [conversation.id, onUpdateThinkingLevel],
  )
  const speed = conversation.speed ?? DEFAULT_SPEED
  const handleSpeedChange = useMemo(
    () =>
      onUpdateSpeed
        ? (next: SpeedLevel) => onUpdateSpeed(conversation.id, next)
        : undefined,
    [conversation.id, onUpdateSpeed],
  )
  /* Lives on the conversation record, not in local state: the interactive
 picker is on the new-session screen, so a reset on a tab switch (ChatPanel
 keys this view by conversation id) would be invisible. */
  const effectiveSystemPrompt =
    conversation.systemPrompt ?? DEFAULT_SYSTEM_PROMPT_STATE
  const abortRef = useRef<AbortController | null>(null)
  const { functionEntries } = useFunctionsCatalog(backend.id)
  const conversationsCtx = useConversationsCtxOptional()
  const connectionState = conversationsCtx?.connectionState

  // The side panel (Context + Side chat) rides beside a real, writable chat;
  // a side chat itself has none. It shows once the chat has started: before
  // that there is nothing to read or to fork.
  const asideAvailable =
    !side && !readOnly && backend.id === 'real' && conversationsCtx !== null
  const asideEnabled =
    asideAvailable &&
    (conversation.started === true || conversation.messages.length > 0)
  const phoneViewport = useMediaQuery(MOBILE_LAYOUT_QUERY)
  const [asideRequest, setAsideRequest] = useState<AsideRequest | null>(null)
  const [asideSheetOpen, setAsideSheetOpen] = useState(false)
  // The pane in sight (the column or the phone drawer), for the header's
  // button and the context items' refresh rules (chat-projects §1.2.4).
  const [asideVisible, setAsideVisible] = useState(false)
  const [sideChatVisible, setSideChatVisible] = useState(false)
  const realBackend = backend.id === 'real'
  const chatCaps = useChatCapabilities(realBackend)
  // The harness that runs this conversation (chat harnesses M2): its model
  // list, its mark and the controls it takes. A side chat runs on its parent's.
  const harnessUi = chatCaps.harnesses && !side && conversationsCtx !== null
  const harnessCatalog = useHarnessCatalog(harnessUi)
  const harnessId = harnessUi
    ? (conversation.harness ??
      (conversation.draft ? harnessCatalog.default : DEFAULT_HARNESS_ID))
    : DEFAULT_HARNESS_ID
  const harness = harnessEntry(harnessCatalog, harnessId)
  const keepsKeysOut = canAskForSecrets({
    ownHarness: harnessId === DEFAULT_HARNESS_ID,
    side: Boolean(side),
    onlyReads: conversation.sessionMetadata?.held_to_reads === conversation.id,
    functions: functionEntries,
  })
  const harnessControls = harnessUi
    ? harness.capabilities
    : ALL_HARNESS_CAPABILITIES
  // Whether a message can join the running turn, or wait for its end: the harness says
  // so for its own loop as well. Without the choice every message does what it did.
  const canJoin =
    chatCaps.sendQueued &&
    (harnessId === DEFAULT_HARNESS_ID || harnessControls.steer)
  const canJoinRef = useRef(canJoin)
  canJoinRef.current = canJoin
  const followUp = useFollowUp()
  // The model list is the harness's (D15): the chat context holds iii's;
  // a conversation on another harness reads its own.
  const ownModelList =
    harnessUi && chatCaps.harnessModels && harnessId !== DEFAULT_HARNESS_ID
  const ownModels = useModelPickerSource(backend.id, ownModelList, {
    harness: harnessId,
    viaHarness: true,
  })
  // Right after a switch the source still holds the earlier agent's list:
  // offering it would send that agent's model to this one. A list never read
  // (null) is not another agent's: the hook's own loading state stands.
  const ownListStale =
    ownModelList &&
    ownModels.listHarness !== null &&
    ownModels.listHarness !== harnessId
  const modelOptions = ownModelList
    ? ownListStale
      ? NO_MODELS
      : ownModels.modelOptions
    : contextModelOptions
  // The harness probe counts as loading too: until it answers there is no
  // list to read, and the picker said "No models" before "Loading…".
  const catalogLoading =
    (ownModelList
      ? ownListStale || ownModels.catalogLoading
      : contextCatalogLoading) ||
    (conversationsCtx?.harnessStatus.loading ?? false)
  // A draft on another harness starts on that harness's model: the last one
  // picked when it is in this list, else the harness's default, else its first.
  const readLastModel = () => (ownModelList ? loadLastModel() : null)
  const lastModel = useSyncExternalStore(
    subscribeLastModel,
    readLastModel,
    readLastModel,
  )
  const ownStartingModel = useMemo(
    () =>
      ownModelList
        ? harnessStartingModel(
            ownModels.listHarness,
            harnessId,
            lastModel,
            ownModels.catalogKeys,
            preferredStartingModel(
              ownModels.presentProviders,
              new Set(ownModels.catalogKeys),
            ),
          )
        : null,
    [
      ownModelList,
      lastModel,
      ownModels.listHarness,
      ownModels.catalogKeys,
      ownModels.presentProviders,
      harnessId,
    ],
  )
  // Discovered sessions (sub-agents, turns other clients sent) carry no
  // client-side model choice: the latest reply's model stands in, and its
  // provider decides the Claude Code surfaces (the chip, the limit card and
  // Details' account row read the same `chatProvider`).
  const effectiveModel = useMemo(
    () => effectiveModelOf(conversation, modelOptions),
    [conversation, modelOptions],
  )
  // A chat on another harness with no model of its own (a switched chat, an
  // imported or discovered one) gets that harness's starting model; a chat
  // whose own agent named one keeps it, so the transcript must be read first.
  const needsStartingModel =
    !side &&
    !readOnly &&
    !conversation.model &&
    (conversation.draft === true ||
      (conversation.hydrated !== false &&
        harnessId !== DEFAULT_HARNESS_ID &&
        !effectiveModel))
  // It comes by itself once the harness's list is read, right after a switch
  // above all: until then a message waits instead of asking for a model.
  const startingModelComing =
    needsStartingModel &&
    ownModelList &&
    (catalogLoading || ownStartingModel !== null)
  useEffect(() => {
    if (!needsStartingModel || !ownStartingModel) return
    conversationsCtx?.setHarness(conversation.id, harnessId, ownStartingModel)
  }, [
    needsStartingModel,
    ownStartingModel,
    conversationsCtx,
    conversation.id,
    harnessId,
  ])
  // An unsent chat that came along from another engine is stored already, but
  // starts here like any new one: what it lacks, or what this engine doesn't
  // have, is what a new chat starts with.
  const arrived =
    conversationsCtx?.arrivedId === conversation.id &&
    !side &&
    !readOnly &&
    conversation.hydrated !== false &&
    conversation.started !== true &&
    conversation.messages.length === 0
  const startsHere = conversation.draft === true || arrived
  // A new chat without a folder is created in no project, or the one that
  // holds the launch folder would take it on its first send. One that arrived
  // is marked then, also after a reload or a send that didn't get through.
  const unsentInNoProject =
    !side &&
    !readOnly &&
    chatCaps.projects &&
    conversation.draft !== true &&
    conversation.hydrated !== false &&
    conversation.started !== true &&
    conversation.messages.every((message) => message.role === 'system') &&
    conversation.sessionMetadata?.surface === 'console' &&
    !conversation.parentId &&
    !conversation.workingDir &&
    !conversation.projectId
  const arrivedModel = !arrived
    ? null
    : ownModelList
      ? ownStartingModel
      : (conversationsCtx?.newChatModel() ?? null)
  const startArrived = conversationsCtx?.startArrived ?? ignoreStart
  useArrivedModel({
    // An agent's own model stands, whatever the list says.
    id: arrived && !conversation.agentProfile?.model ? conversation.id : null,
    model: conversation.model ?? null,
    ready:
      chatCaps.loaded &&
      !catalogLoading &&
      modelOptions.length > 0 &&
      (ownModelList ||
        conversationHarnessId(conversation) === DEFAULT_HARNESS_ID),
    options: modelOptions,
    startingModel: arrivedModel,
    onStart: startArrived,
  })
  // Each answer's footer reads "<harness> · <model>" (D7, D13).
  const replyHarness = useMemo<ReplyHarness | null>(
    () => (harnessUi ? { modelOptions, catalog: harnessCatalog } : null),
    [harnessUi, modelOptions, harnessCatalog],
  )
  const harnessSendRef = useRef<{ harness?: string; compact: boolean }>({
    compact: true,
  })
  harnessSendRef.current = {
    harness: harnessUi ? harnessId : undefined,
    compact: compactIsCommand(harnessId, harnessControls),
  }
  const chatProjects = useChatProjects(realBackend)
  const chatSettings = useChatSettings(realBackend)
  // The conversation's side chats as this tab's session list has them:
  // their activity re-reads the context items (titles, counts, running).
  const listedConversations = conversationsCtx?.conversations
  const sideChatsHere = useMemo(
    () =>
      asideEnabled && listedConversations
        ? findSideChat(listedConversations, conversation.id)
        : [],
    [asideEnabled, listedConversations, conversation.id],
  )
  const sideTick = sideChatsHere
    .map((c) => `${c.id}:${c.updatedAt}:${c.status ?? ''}:${c.title}`)
    .join('|')
  // The state of its sub-agents: a turn that began or ended has new times.
  const agentTick = useMemo(
    () =>
      asideEnabled && listedConversations
        ? subagentTick(listedConversations, conversation.id)
        : '',
    [asideEnabled, listedConversations, conversation.id],
  )
  const contextItems = useContextItems(conversation.id, {
    enabled: asideEnabled && chatCaps.contextItems,
    visible: asideVisible,
    messageTick: `${conversation.messages.length}|${sideTick}|${agentTick}`,
  })
  // Side chats from the engine (`harness::side-chat::*`), several per
  // conversation; without them the pane keeps its own one-fork side chat.
  const engineSideChats = asideEnabled && chatCaps.sideChats
  // A fork is a copy: none where the harness can't go on from an earlier
  // message.
  const copiesGoOn = harnessForks(harnessId, harnessControls)
  const conversationMetadata = conversation.sessionMetadata
  const dismissedPrKeys = useMemo(
    () =>
      new Set(dismissedPullRequests({ sessionMetadata: conversationMetadata })),
    [conversationMetadata],
  )
  const relatedCount = useRelatedChatCount(
    conversation,
    listedConversations ?? NO_CONVERSATIONS,
    contextItems.items,
    engineSideChats,
  )
  const gathered = contextItems.items
  // The chat on screen: its text says how what is linked stands.
  const linked = useLinkedItems(
    linkHolder(conversation, conversationsCtx?.conversations ?? []),
    realBackend && visible,
    conversation.status,
  )
  const contextCount = useMemo(() => {
    if (!gathered) return relatedCount
    const pullRequests = gathered.pull_requests.filter(
      (pr) => !dismissedPrKeys.has(`${pr.repo}#${pr.number}`),
    )
    return (
      contextItemCount(gathered, relatedCount, dismissedPrKeys) +
      linkedExtra(linked, {
        pullRequests,
        links: gathered.links,
      })
    )
  }, [gathered, relatedCount, dismissedPrKeys, linked])
  const [detailsOpen, setDetailsOpen] = useState(false)
  const titleRef = useRef<HTMLButtonElement>(null)
  const [detailsSection, setDetailsSection] = useState<
    ConversationDetailsSection | undefined
  >(undefined)
  const openDetails = useCallback((section?: ConversationDetailsSection) => {
    setDetailsSection(section)
    setDetailsOpen(true)
  }, [])
  const chatProject =
    conversation.projectId && conversation.projectId !== NO_PROJECT
      ? (chatProjects.projects.find(
          (project) => project.id === conversation.projectId,
        ) ?? null)
      : null
  const folderProject = projectOf(
    conversation.workingDir,
    chatProjects.projects,
  )
  // In the header's chips: the folder of a chat that is in a project.
  const chipFolder = chatProject ? conversation.workingDir : null
  // A new chat in the project starts in this chat's folder when it is one of
  // the project's, else in the project's first.
  const projectFolder = chatProject
    ? (chatProject.folders.find(
        (folder) =>
          conversation.workingDir === folder ||
          conversation.workingDir?.startsWith(`${folder}/`),
      ) ?? chatProject.folders[0])
    : undefined
  const newChatInProject =
    onCreateInProject && projectFolder
      ? () => onCreateInProject(projectFolder)
      : undefined
  // The folder chip's colour: the chat's project, else (a chat with none
  // yet) the project the chosen folder belongs to.
  const composerProjectColor = (chatProject ?? folderProject)?.color
  // Claude Code accounts (chat-projects §4.3): the chip and the limit card,
  // for claude-code conversations on an engine with the whole feature.
  const claudeAccounts = useClaudeAccounts(realBackend)
  // The chip is for wide surfaces only (D138): the ADE wider than 768.
  const wideHeader = useMediaQuery(WIDE_HEADER_QUERY)
  // Putting the pane away is a request the pane carries out itself: it
  // knows whether it is the column (fold it) or the drawer beside a narrow
  // chat (close it). Writing the column's stored state alone left the
  // drawer open.
  const [asideHideSeq, setAsideHideSeq] = useState(0)
  const hideAside = useCallback(() => {
    if (phoneViewport) setAsideSheetOpen(false)
    else setAsideHideSeq((seq) => seq + 1)
  }, [phoneViewport])
  // The name opens Conversation details (§1.3.5).
  const canEditDetails =
    conversationsCtx !== null &&
    !side &&
    !readOnly &&
    conversation.draft !== true
  const showAside = useCallback(
    (tab: AsideTab, quote?: SideChatQuote) =>
      setAsideRequest((current) => ({
        seq: (current?.seq ?? 0) + 1,
        tab,
        ...(quote ? { quote } : {}),
      })),
    [],
  )
  // An observer roll-up in the transcript opens the section that lists them.
  const showObservers = useCallback(
    (section: string) =>
      setAsideRequest((current) => ({
        seq: (current?.seq ?? 0) + 1,
        tab: 'context',
        section,
      })),
    [],
  )
  // The quote waiting in the side chat's composer, and the ones it sent:
  // their source messages stay marked here while the side chat holds them.
  const [pendingQuote, setPendingQuote] = useState<SideChatQuote | null>(null)
  const askInSideChat = useCallback(
    (quote: SideChatQuote) => {
      setPendingQuote(quote)
      showAside('side-chat', quote)
    },
    [showAside],
  )
  // The quotes every side chat of this chat sent (and the one waiting):
  // their source messages stay marked here while a side chat holds them.
  // Keyed on the quotes themselves, so the marks (and every message reading
  // them) stay put while a reply streams.
  const sentQuotesKey = JSON.stringify(
    sideChatsHere.map((c) => c.sessionMetadata?.[SIDE_CHAT_QUOTES_KEY] ?? null),
  )
  // biome-ignore lint/correctness/useExhaustiveDependencies: sentQuotesKey stands for the side chats' quotes
  const sentQuotes = useMemo(
    () => sideChatsHere.flatMap((c) => sideChatQuotes(c)),
    [sentQuotesKey],
  )
  const heldQuotes = useMemo(
    () => (pendingQuote ? [...sentQuotes, pendingQuote] : sentQuotes),
    [sentQuotes, pendingQuote],
  )
  // The mark under each message a side chat was forked at opens it.
  const openSideChat = useCallback(
    (id: string) =>
      setAsideRequest((current) => ({
        seq: (current?.seq ?? 0) + 1,
        tab: 'side-chat',
        openId: id,
      })),
    [],
  )
  const markPairs: [string, SideChatMark[]][] = []
  if (engineSideChats) {
    const rows = sideChatRows(
      contextItems.items?.side_chats,
      conversationsCtx?.conversations ?? [],
      conversation.id,
    ).sort((a, b) => a.createdAt - b.createdAt)
    const byMessage = new Map<string, SideChatMark[]>()
    for (const row of rows) {
      const entryId = row.fromEntryId
      if (!entryId) continue
      // The last row the entry rendered: a reply split around its calls
      // carries the mark under its end.
      let target: string | null = null
      for (const message of conversation.messages) {
        if (belongsToEntry(message.id, entryId)) target = message.id
      }
      if (!target) continue
      byMessage.set(target, [
        ...(byMessage.get(target) ?? []),
        { id: row.id, title: row.title },
      ])
    }
    markPairs.push(...byMessage)
  }
  const markKey = JSON.stringify(markPairs)
  const sideChatMarks = useMemo(
    () => new Map<string, SideChatMark[]>(JSON.parse(markKey)),
    [markKey],
  )
  const sideChatValue = useMemo(
    () =>
      asideEnabled
        ? {
            quotedIds: new Set(heldQuotes.map((quote) => quote.messageId)),
            ...(engineSideChats
              ? {
                  marks: sideChatMarks,
                  open: openSideChat,
                }
              : {}),
          }
        : null,
    [asideEnabled, heldQuotes, engineSideChats, sideChatMarks, openSideChat],
  )
  // Another harness's list hasn't been read right after a load.
  const forksKnown =
    chatCaps.loaded &&
    (harnessId === DEFAULT_HARNESS_ID || harnessCatalog !== BUILT_IN_CATALOG)
  const forksHere =
    realBackend &&
    forksKnown &&
    chatCaps.fork &&
    copiesGoOn &&
    !side &&
    !readOnly
  const started = conversation.draft !== true
  const forkStartedRef = useRef(() => {})
  const forkFailedRef = useRef((_why: string) => {})
  const { links: forkLinks, forkFromHere } = useForkChat({
    conversation,
    known: listedConversations,
    canFork: forksHere && started,
    working: isStreaming || conversation.status === 'working',
    onStarted: () => forkStartedRef.current(),
    onFailed: (why) => forkFailedRef.current(why),
  })
  // Nothing copied is in sight to stand under: the line opens the chat.
  const forkedFromAtTop =
    !side &&
    forkLinks.original?.under === null &&
    conversation.hydrated !== false &&
    conversation.history?.hasMore !== true ? (
      <ForkedFrom original={forkLinks.original} />
    ) : undefined
  // A quote card's way back: land this transcript on its source message.
  const [quoteFocusId, setQuoteFocusId] = useState<string | null>(null)
  const sideQuotesValue = useMemo(
    () =>
      side
        ? {
            quotes: side.quotes ?? [],
            jump: (quote: SideChatQuote) => side.onJumpToQuote?.(quote),
          }
        : null,
    [side],
  )
  // An engine side chat's replies: summary cards and "Bring back".
  const sideSummariesKey = (side?.summaries ?? []).join('\n')
  const onBringBack = side?.onBringBack
  const bringBackLabel = side?.bringBackLabel ?? 'Bring back'
  const sideRepliesValue = useMemo(
    () =>
      onBringBack
        ? {
            summaries: new Set(
              sideSummariesKey ? sideSummariesKey.split('\n') : [],
            ),
            bringBack: onBringBack,
            bringBackLabel,
          }
        : null,
    [onBringBack, sideSummariesKey, bringBackLabel],
  )
  const sideSince = side?.since
  const sideFrom = side?.fromEntry
  const { held: heldCalls, answer: answerHeldCall } = useHeldCalls(
    backend,
    conversation.id,
  )
  // The first message while the chat starts, until its own row is there. It is
  // only drawn: Stop and a failure take it away with nothing to clean up.
  const going = useGoingMessage(conversation.id)
  const messages = useMemo(
    () =>
      going && !conversation.messages.some(({ id }) => id === going.id)
        ? [...conversation.messages, going]
        : conversation.messages,
    [conversation.messages, going],
  )
  const messageGoes = messages !== conversation.messages
  const shownMessages = useMemo(
    () =>
      withHeldCalls(
        sideSince === undefined
          ? messages
          : sideChatMessages(messages, sideSince, sideFrom),
        heldCalls,
      ),
    [messages, sideSince, sideFrom, heldCalls],
  )
  const workingDirEnabled =
    !readOnly &&
    backend.id === 'real' &&
    (conversationsCtx ? conversationsCtx.shellAvailable : false)
  // Until the shell probe answers, the composer holds the folder chip's
  // place (disabled), so the chip arriving does not push the input down.
  const workingDirPending =
    !readOnly &&
    backend.id === 'real' &&
    !workingDirEnabled &&
    (conversationsCtx?.shellLoading ?? false)
  const workingDirRef = useRef(conversation.workingDir ?? null)
  workingDirRef.current = conversation.workingDir ?? null
  const conversationIdRef = useRef(conversation.id)
  conversationIdRef.current = conversation.id
  // Files in the composer's `@` / `#` menus come from the shell worker's
  // quick-open search under the session's folder; without shell there is
  // no folder and no search.
  const conversationWorkingDir = conversation.workingDir ?? null
  const searchFiles = useMemo(
    () =>
      workingDirEnabled && conversationWorkingDir
        ? createWorkspaceFileSearch(conversationWorkingDir)
        : undefined,
    [workingDirEnabled, conversationWorkingDir],
  )
  // The `#` menu adds the pull requests of the folder's repository when the
  // optional github worker is there to read them.
  const githubAvailable = conversationsCtx?.githubAvailable ?? false
  const searchPullRequests = useMemo(
    () =>
      workingDirEnabled && githubAvailable && conversationWorkingDir
        ? createPullRequestSearch(conversationWorkingDir)
        : undefined,
    [workingDirEnabled, githubAvailable, conversationWorkingDir],
  )
  // Worker mention searches (`@kanban:…`) learn which chat and folder they
  // were asked from; a provider may rank by it or leave the asking session out.
  const mentionContext = useMemo(
    () => ({
      session_id: conversation.id,
      ...(conversationWorkingDir
        ? { working_dir: conversationWorkingDir }
        : {}),
    }),
    [conversation.id, conversationWorkingDir],
  )
  // A worker that joins (or leaves) brings (or takes) its `@name` with it.
  useMentionProviderRefresh(backend.id === 'real')
  // A clicked file pill opens the shell explorer on that file — on the
  // referenced lines when the mention carries a window. Relative mentions
  // resolve against the session's folder; absolute ones (a file referenced
  // from a shell rooted elsewhere) go as they are.
  const [fileOpenError, setFileOpenError] = useState<string | null>(null)
  const handleOpenFileMention = useCallback(
    (ref: FileMentionRef) => {
      if (!workingDirEnabled) return
      setFileOpenError(null)
      try {
        openChatFile({ ...ref, inFolder: true }, workingDirRef.current, {
          chatId: conversation.id,
          workingDir: workingDirRef.current,
          opener: document.activeElement,
        })
      } catch (error) {
        setFileOpenError(
          error instanceof Error ? error.message : 'Could not open this file.',
        )
      }
    },
    [workingDirEnabled, conversation.id],
  )
  const workingDirActivationRef = useRef<{
    path: string
    keeps: boolean
    token: symbol
    promise: Promise<string | null | undefined>
  } | null>(null)
  const [workingDirResolving, setWorkingDirResolving] = useState(false)
  /** What is wrong with the chat's folder, for as long as it is in `dir`. */
  const [folderProblem, setFolderProblem] = useState<{
    dir: string
    message: string
  } | null>(null)
  const folderError =
    folderProblem?.dir === conversationWorkingDir ? folderProblem.message : null
  const chatStarting = useChatStarting(conversation.id)
  const makingWorktree = useMakingWorktree(conversation.id)
  const folderSetup = useFolderSetup(conversation.id)
  const conversationNowRef = useRef(conversation)
  conversationNowRef.current = conversation
  // Its session was made by this view, also before the chat shows it.
  const sessionBegunRef = useRef(false)
  // Counts what a send that waits must not outlast: the folder being gone, and
  // a Stop.
  const [heldSendDrops, setHeldSendDrops] = useState(0)
  const harnessBlocked = conversationsCtx
    ? isChatBlockedByHarness(conversationsCtx.harnessStatus)
    : false
  // The session list can render a server session before its transcript read
  // finishes. Until then, an empty local message list says nothing about
  // whether this is the first turn, so defer the whole request.
  const sessionHydrating = isSessionSubmitBlockedByHydration({
    realBackend: backend.id === 'real',
    draft: conversation.draft,
    hydrated: conversation.hydrated,
  })
  // After a break in the connection, until it is known that no other device
  // sent this chat's draft meanwhile.
  const draftUnclear = useDraftUnclear(conversation.id)
  const cloningProject = realBackend
    ? projectOfChat(conversation, chatProjects.projects)
    : null
  const { projectCloneBanner, projectCloneSendBlockReason } =
    useProjectCloneBanner(cloningProject)
  // Its folder isn't there yet: nothing is sent, and nothing takes its place.
  const awaitsClone = projectCloneSendBlockReason !== null
  // Until they are read, nobody knows whether the chat's is being cloned.
  const projectsPending = chatProjects.available && !chatProjects.loaded
  const projectsRef = useRef(chatProjects.projects)
  projectsRef.current = chatProjects.projects
  // A folder that was only filled in goes with the project that was to bring
  // it. Only a list that was read says that the project is gone.
  const projectsKnown =
    chatProjects.available && chatProjects.loaded && chatProjects.error === null
  useEffect(() => {
    const awaits = conversation.workingDirAwaits
    if (!conversation.draft || conversation.workingDir == null || !awaits)
      return
    if (projectsKnown && !chatProjects.projects.some(({ id }) => id === awaits))
      onUpdateWorkingDir(conversation.id, null)
  }, [
    projectsKnown,
    chatProjects.projects,
    conversation.id,
    conversation.draft,
    conversation.workingDir,
    conversation.workingDirAwaits,
    onUpdateWorkingDir,
  ])
  const executionBlocked =
    readOnly ||
    harnessBlocked ||
    sessionHydrating ||
    draftUnclear ||
    workingDirResolving ||
    chatStarting
  // Only sending waits for the clone: the model and the rest can be chosen.
  const sendBlocked = executionBlocked || awaitsClone
  const submitBlocked = sendBlocked || checkingImportedTurn || importNeedsSetup
  const submitBlockedRef = useRef(sendBlocked)
  submitBlockedRef.current = sendBlocked
  // biome-ignore lint/correctness/useExhaustiveDependencies: session status changes announce newly established turns; importCheck re-runs the check on Retry.
  useEffect(() => {
    if (
      !imported ||
      readOnly ||
      backend.id !== 'real' ||
      harnessBlocked ||
      (connectionState !== undefined && connectionState !== 'connected')
    )
      return
    let current = true
    void getIiiClient()
      .then((client) => getTurnStatus(client, conversation.id))
      .then((status) => {
        if (!current) return
        setImportedTurnEstablished(Boolean(status?.turn_id))
        setImportTurnError(null)
      })
      .catch((error) => {
        if (current) setImportTurnError(errText(error))
      })
    return () => {
      current = false
    }
  }, [
    imported,
    readOnly,
    backend.id,
    harnessBlocked,
    conversation.id,
    conversation.status,
    connectionState,
    importCheck,
  ])
  // This view is keyed by conversation, so mounting IS opening a session:
  // the caret belongs in the composer, on the devices where that is free.
  const focusComposerOnOpen = useMediaQuery(DESKTOP_POINTER_QUERY) && takesCaret
  const mayFocus = useContext(ComposerMayFocus)

  /* What the model on the other end can do with a picture, read at send time
 rather than closed over: the send and edit-queued callbacks are built
 before the catalog lookup below, and a model switched between typing and
 sending has to be the one the guard judges. Filled in further down. */
  const visionRef = useRef<{ supports?: boolean; model: string | null }>({
    supports: undefined,
    model: null,
  })

  // Live view of the transcript for the long-running stream loop: the
  // session-events reconciler (use-conversations) may add/replace rows while
  // a turn is in flight, and dedupe-by-functionCallId must see them.
  const messagesRef = useRef(conversation.messages)
  messagesRef.current = conversation.messages

  // The background shells and monitors the conversation's harness reports
  // (chat harnesses H26; Claude Code's, on `claude-code`): the tray above the
  // composer, the chip on the call that started a shell, the live card under
  // a Monitor call. Only for a harness whose row declares
  // `capabilities.background` on an engine with its four
  // `<harness>::background::*` functions. A store outside React's tree: this
  // view holds it and never redraws on a notice; the tray, each chip and each
  // card read their own slice.
  const backgroundStore = useBackgroundStore({
    sessionId: conversation.id,
    harness:
      realBackend && harnessUi && conversation.draft !== true
        ? backgroundHarness(harness, chatCaps.backgroundHarnesses)
        : null,
    // A sub-agent's transcript (its harness is the agent's, `metadata.agent`):
    // the harness answers for its own items and tags their notices with it.
    transcript: conversation.parentId !== undefined,
  })
  // One row at the end of the chat for all it waits for, in every harness.
  const showsWaiting = chatCaps.waiting && !conversation.draft
  const waiting = useWaiting({
    conversationId: conversation.id,
    enabled: showsWaiting,
    namesCommands: chatCaps.namesCommands,
    waitingList: backend.waitingList,
    onWaitingChanged: backend.onWaitingChanged,
    stopWaiting: backend.stopWaiting,
  })
  const approvalsHere = useMemo(
    () =>
      new Set(
        conversation.messages.flatMap((message) =>
          message.role === 'function-call' &&
          message.pendingApproval &&
          message.sessionId
            ? [message.sessionId]
            : [],
        ),
      ),
    [conversation.messages],
  )
  // Driver-owned session status from session-manager (status-changed events);
  // covers reloads and turns observed from another tab. Local isStreaming
  // covers the gap before the first status event lands.
  const serverWorking = conversation.status === 'working'
  // A stop is honoured on the spot: the moment the reader asks, the turn
  // reads as over here — composer back to Send, waiting indicator gone —
  // while the harness winds the real turn down (a running call can take it
  // a while). The override lifts once the server reports idle, or when the
  // stop RPC itself fails and the turn is genuinely still running.
  const [stopRequested, setStopRequested] = useState(false)
  // A Stop of this chat, from any view, is still going out: an Enter waits in
  // the composer until it has.
  const stopGoingOut = useSyncExternalStore(
    onStopGoingOut,
    () => isStopGoingOut(conversation.id),
    () => false,
  )
  useEffect(() => {
    if (!serverWorking && !isStreaming) setStopRequested(false)
  }, [serverWorking, isStreaming])
  // biome-ignore lint/correctness/useExhaustiveDependencies: a stop belongs to one conversation; switching drops it.
  useEffect(() => {
    setStopRequested(false)
  }, [conversation.id])
  const streamingIndicator = (isStreaming || serverWorking) && !stopRequested
  // Until the turn has really ended, a stopped one too: it works in the folder
  // it began in. The ref is for what waits for an answer meanwhile.
  const turnRunning = isStreaming || serverWorking
  const turnRunningRef = useRef(turnRunning)
  turnRunningRef.current = turnRunning
  useChangesAfterTurn({
    chatId: conversation.id,
    cwd: conversation.workingDir ?? null,
    running: streamingIndicator,
    completed:
      conversation.status === 'done' &&
      !conversation.statusReason &&
      !stopRequested,
    sideChatOpen: sideChatVisible,
    off: side !== undefined,
  })
  // What went wrong around the model is one row per spell, only in the list.
  const [withTroubles] = useState(createModelTroubles)
  const listedMessages = useMemo(
    () =>
      withTroubles(shownMessages, {
        // Also in the moment after Stop, until the harness has stopped.
        working: isStreaming || serverWorking,
        carriesOnAt: null,
        scheduled: conversation.kind === 'automation',
      }),
    [
      withTroubles,
      shownMessages,
      isStreaming,
      serverWorking,
      conversation.kind,
    ],
  )
  const waitRecord = useLimitWait(conversation.id, realBackend)
  // Approval UI + `approval::*` RPC require BOTH the harness AND the optional
  // standalone approval-gate worker. The gate owns `approval::*`; without it,
  // enabling approval would call functions nobody hosts, so we treat approval
  // as off and let calls run ungated.
  const approvalEnabled =
    backend.id === 'real' &&
    (conversationsCtx
      ? isHarnessAvailable(conversationsCtx.harnessStatus) &&
        conversationsCtx.approvalGateAvailable
      : false)
  const approvalSettings = useApprovalSettings(conversation.id, approvalEnabled)
  const { settled: modeSettled } = approvalSettings
  /* What goes on without a send of its own waits for this chat's permission mode as a
     send does: one just picked can still be on its way to the gate. */
  const modeIsSet = useCallback(async () => {
    try {
      await modeSettled()
    } catch (error) {
      throw new Error(
        `this chat's permission mode could not be read or set — ${errText(error)}`,
      )
    }
  }, [modeSettled])
  const { resumeQueued, resumeTurn } = backend
  const resumeQueuedOnceSet = useMemo(
    () =>
      resumeQueued &&
      (async (id: string) => {
        await modeIsSet()
        return resumeQueued(id)
      }),
    [resumeQueued, modeIsSet],
  )
  const resumeTurnOnceSet = useMemo<typeof resumeTurn>(
    () =>
      resumeTurn &&
      (async (id, options) => {
        await modeIsSet()
        await resumeTurn(id, options)
      }),
    [resumeTurn, modeIsSet],
  )
  const limitWait = useLimitWaitEntry(waitRecord, modeIsSet)
  const [steered, onSteered, onSteeredLost] = useSteerMarks(conversation.id)
  const steerMarks = useOncePerRun(conversation.messages, steered)

  // The ACP agent's mode and other options in this chat, kept by acp-client.
  // `harnessUi` is never true in a side chat, which runs on its parent's.
  const agentAnswers = chatCaps.optionHarnesses.includes(harnessId)
  const keepsOptions = useKeepsOptions(harnessId, agentAnswers)
  const agentKeepsOptions = realBackend && harnessUi && keepsOptions
  const agentModel = effectiveModel
    ? (parseCatalogModelKey(effectiveModel)?.id ?? effectiveModel)
    : null
  const agentOptions = useAgentOptions({
    sessionId: conversation.id,
    harness: agentKeepsOptions && agentAnswers ? harnessId : null,
    model: agentModel,
    running: streamingIndicator,
    ready: harness.state === 'ready',
  })

  // For the picker only when they are the picked model's. An older worker does
  // not say whose they are: then all of them stay in the pill.
  const pickerAgent =
    agentModel && agentOptions?.view.model === agentModel ? agentOptions : null
  // Options that came with the model for new chats, or were chosen in the New
  // chat dialog, stay with the chat; its first message brings them, also when
  // that one has to be sent again.
  const optionsWithAgent =
    agentKeepsOptions &&
    !(conversation.draft && conversation.seatedBy === 'default') &&
    !(
      conversation.modelOptions &&
      conversation.hydrated !== false &&
      !turnEstablishedFrom(conversation.messages)
    )
  const pickerOptions = useMemo(
    () =>
      optionsWithAgent
        ? withAgentValues(modelOptions, effectiveModel, pickerAgent)
        : modelOptions,
    [optionsWithAgent, modelOptions, effectiveModel, pickerAgent],
  )

  const promptWords = useMemo(() => {
    const model = effectiveModel ?? side?.locked?.model
    const option = pickerOptions.find(({ id }) => id === model)
    return option && harnessControls.effort
      ? promptWordsOf(optionDescriptorsOf(option))
      : undefined
  }, [
    pickerOptions,
    effectiveModel,
    side?.locked?.model,
    harnessControls.effort,
  ])

  // Stop requested but not yet finalized server-side. Disables the stop button
  // until status-changed flips the indicator off. The ref is the dedupe guard:
  // synchronous (two clicks in one frame can't both pass, unlike closure
  // state) and readable outside a state updater (React forbids side effects
  // inside updaters — Strict Mode double-invokes them).
  const [stopping, setStopping] = useState(false)
  const stopRequestedRef = useRef(false)
  // Sibling latch for the queue-drain flag: unlike stopRequestedRef it is
  // NEVER reset by the abortRun-failure retry path or the indicator effect —
  // only by the next stream this tab opens. A stream that saw ANY stop
  // attempt must not claim its leftovers are `delivering…` (a cancelled
  // turn's queue lands in the transcript unreacted).
  const stopSeenRef = useRef(false)
  useEffect(() => {
    if (!streamingIndicator) {
      stopRequestedRef.current = false
      setStopping(false)
    }
  }, [streamingIndicator])

  // Messages queued mid-stream (MOT-3837): shown at the end of the chat until the
  // harness drains them into the transcript. Each draft carries the predicted
  // entry id of its eventual transcript row.
  const [queuedDrafts, setQueuedDrafts] = useState<UserMessage[]>([])
  const awayRef = useRef(false)
  // Queue rows read `delivering…` instead of `queued` while this is set —
  // see the drain-window block below `queuedStrip` for who sets/clears it.
  const [drainingQueue, setDrainingQueue] = useState(false)

  // Drafts belong to one conversation; never leak across switches. The
  // drain flag rides along — it describes the previous conversation's turn.
  // As the chat is left, not as it is shown: coming back to it after the turn
  // ended, the flush below would find them first and show them as sent.
  // biome-ignore lint/correctness/useExhaustiveDependencies: reset on id change only
  useEffect(() => {
    awayRef.current = false
    return () => {
      awayRef.current = true
      setQueuedDrafts([])
      setDrainingQueue(false)
    }
  }, [conversation.id])

  // Pop a draft into the chat the moment its drained row (same predicted
  // entry id) arrives via session events — the transcript owns it from there.
  useEffect(() => {
    if (queuedDrafts.length === 0) return
    const ids = new Set(conversation.messages.map((m) => m.id))
    setQueuedDrafts((drafts) => {
      const next = drafts.filter((d) => !ids.has(d.id))
      return next.length === drafts.length ? drafts : next
    })
  }, [conversation.messages, queuedDrafts.length])

  // Drafts this tab has handed to the harness but not heard back about: they
  // are not browsable yet (an edit would race the enqueue), so they stay
  // out of the composer's ↑ list until `queueMessage` answers.
  const [pendingQueueIds, setPendingQueueIds] = useState<ReadonlySet<string>>(
    () => new Set(),
  )
  // The queued message the composer is editing (`null` = a live draft). It
  // was taken back out of the harness's queue when browsing began, so the
  // composer is the only copy; the strip hides its row meanwhile.
  const [browsedQueuedId, setBrowsedQueuedId] = useState<string | null>(null)
  // Bumped to remount the composer so it picks up a draft written for it.
  // The Composer clears itself as soon as it hands a payload over, but an imported session is
  // only checked after that: a send it turns away goes back into the draft, and the Composer
  // remounts to pick the text and chips up again.
  const [composerGeneration, setComposerGeneration] = useState(0)
  /** What the composer was filled with, or what was written in it since. */
  const composerWordsRef = useRef('')
  const composerGenerationRef = useRef(composerGeneration)
  composerGenerationRef.current = composerGeneration
  // The composer a returned message came back in takes the caret from the one
  // it replaces, and otherwise as a chat that opens does, but never from
  // somebody who is elsewhere by then.
  const [refilled, setRefilled] = useState({
    generation: 0,
    caret: 'free' as 'box' | 'free' | 'elsewhere',
  })
  useEffect(() => {
    const refill = () => {
      const { activeElement: at, body } = document
      const shell = at?.closest('.composer-shell')
      const free =
        !at || at === body || viewRef.current?.contains(shell ?? null)
      setRefilled({
        generation: composerGenerationRef.current + 1,
        caret: !free
          ? 'elsewhere'
          : at?.closest('.composer-editor')
            ? 'box'
            : 'free',
      })
      setComposerGeneration((generation) => generation + 1)
    }
    const off = [
      onComposerRefill(conversation.id, refill, () => composerWordsRef.current),
      onDraftReplaced(conversation.id, refill),
    ]
    return () => {
      for (const stop of off) stop()
    }
  }, [conversation.id])
  // Before the effect below: it looks at the draft as the chat is left, and has
  // to find on return what that one put there.
  useDraftOnReturn(conversation.id, conversationsCtx, () =>
    setComposerGeneration((generation) => generation + 1),
  )
  // Answers waiting until the chat can send (`Composer`). One that still
  // waits when the chat closes stays in its draft.
  const heldSendsRef = useRef<HeldSend[]>([])
  const draftsRef = useRef(conversationsCtx)
  draftsRef.current = conversationsCtx
  useEffect(
    () => () => {
      const held = heldSendsRef.current.splice(0)
      if (held.length === 0) return
      const typed = draftsRef.current?.getDraftText(conversation.id)?.trim()
      draftsRef.current?.setDraftText(
        conversation.id,
        [...(typed ? [typed] : []), ...held.map(({ text }) => text)].join(
          '\n\n',
        ),
      )
      for (const { settled } of held) settled()
      // Another view of the chat shows it too, or its next letter would save
      // over it. One that opens in this same moment is there a turn later.
      queueMicrotask(() => refillComposers(conversation.id))
    },
    [conversation.id],
  )
  const queuedDraftsRef = useRef(queuedDrafts)
  queuedDraftsRef.current = queuedDrafts
  // The send path is defined further down (it needs the turn machinery);
  // queued edits reach it through this ref.
  const sendQueuedEditRef = useRef<
    (payload: QueuedEditPayload, reason: KeptReason, id: string) => void
  >(() => {})
  const caret =
    composerGeneration > 0 && refilled.generation === composerGeneration
      ? refilled.caret
      : 'free'
  // Messages that were not sent, back in the chat's draft with their files,
  // ahead of what is there by now.
  const putBack = useCallback(
    (
      conversationId: string,
      rows: readonly (QueuedRow & { attachments?: Attachment[] })[],
    ) => {
      if (!conversationsCtx) return
      const { getDraftText, getDraftAttachments } = conversationsCtx
      const files = filesWithPulledBack(
        getDraftAttachments(conversationId),
        rows,
      )
      conversationsCtx.setDraftText(
        conversationId,
        draftWithPulledBack(getDraftText(conversationId), rows),
      )
      if (files.length > 0) {
        conversationsCtx.setDraftAttachments(conversationId, files)
      }
    },
    [conversationsCtx],
  )
  const keepQueuedAsDraft = useStableCallback(
    (
      conversationId: string,
      payload: QueuedEditPayload,
      reason: KeptReason,
    ) => {
      if (!conversationsCtx) return
      putBack(conversationId, [{ id: 'queued-edit', ...payload }])
      flushSync(() => refillComposers(conversationId))
      onAppendMessage(
        conversationId,
        reason === 'unsure'
          ? makeSystemNotice(EDIT_UNSURE, 'warn')
          : makeSystemNotice(
              reason === 'edit'
                ? 'Your edit was not sent. It is back in the composer.'
                : pulledBackNotice(1),
            ),
      )
    },
  )
  const stopAndHold = chatCaps.stopAndHold ? backend.stopAndHold : undefined
  // Which way the last Stop went: the harness can come and go since.
  const [stopHolds, setStopHolds] = useState(false)
  const heldQueue = useHeldQueue({
    conversationId: conversation.id,
    running: streamingIndicator,
    stopping: stopRequested && !stopHolds && (isStreaming || serverWorking),
    holding: stopGoingOut && stopHolds,
    pending: pendingQueueIds,
    readable: !!backend.listQueued && !conversation.draft && !readOnly,
    resumeQueued: resumeQueuedOnceSet,
    removeQueued: backend.removeQueued,
    warn: (text) =>
      onAppendMessage(conversation.id, makeSystemNotice(text, 'warn')),
  })
  /* The speed a send names: only for a model that advertises speed tiers
 (anything else keeps today's request byte-for-byte), and then always,
 standard included, so switching back from Fast takes effect on the next
 turn instead of the harness carrying the last turn's choice forward. */
  const sendSpeed = useMemo(() => {
    const match = modelOptions.find((o) => o.id === effectiveModel)
    return speedOptionsFor(match).length > 0
      ? effectiveSpeed(match, speed)
      : undefined
  }, [modelOptions, effectiveModel, speed])
  /* The effort a send names: the one the picker shows. A level the model does
     not list (a profile's, or one it had before) shows as its default, and an
     agent would fail the turn over it. Rows with the older fields only keep
     today's request. */
  const sendThinkingLevel = useMemo(() => {
    const match = modelOptions.find((o) => o.id === effectiveModel)
    return turnEffort(match, thinkingLevel)
  }, [modelOptions, effectiveModel, thinkingLevel])
  const resume = useResume({
    conversationId: conversation.id,
    idle:
      chatCaps.resume &&
      !streamingIndicator &&
      !stopRequested &&
      !stopGoingOut &&
      !conversation.draft &&
      !readOnly,
    held: heldQueue.held.size,
    revision: conversation.updatedAt,
    resumeState: backend.resumeState,
    onResumeChanged: backend.onResumeChanged,
    resumeTurn: resumeTurnOnceSet,
    picked: useMemo(
      () =>
        // A side chat is locked to its conversation's model.
        side || !effectiveModel
          ? {}
          : {
              model: effectiveModel,
              thinkingLevel: sendThinkingLevel,
              speed: sendSpeed,
            },
      [side, effectiveModel, sendThinkingLevel, sendSpeed],
    ),
    releasing: heldQueue.releasing,
  })
  const queuedStripRef = useRef<ReturnType<typeof queuedStripRows>>([])
  const goal = useMemo(
    () => goalOf(conversation.sessionMetadata, conversation.id),
    [conversation.sessionMetadata, conversation.id],
  )
  const {
    rows: queuedRows,
    setRows: setServerQueued,
    drop: dropQueued,
  } = heldQueue
  // The queue has a goal's message without its `/goal`: here it is as typed.
  const serverQueued = useMemo(
    () =>
      queuedRows.map((row) =>
        row.id === goal?.messageId
          ? { ...row, text: `/goal ${row.text}` }
          : row,
      ),
    [queuedRows, goal?.messageId],
  )
  const serverQueuedRef = useRef(serverQueued)
  serverQueuedRef.current = serverQueued
  // Messages that wait for the end of the turn. One leaves the queue before an edit of
  // it can be sent anew, so they are remembered.
  const afterTurnRef = useRef(new Set<string>())
  for (const row of serverQueued) {
    if (row.afterTurn) afterTurnRef.current.add(row.id)
    else afterTurnRef.current.delete(row.id)
  }
  const storedOriginal = useCallback((id: string) => {
    const row = serverQueuedRef.current.find((r) => r.id === id && r.plain)
    return row && { text: row.text, attachments: [] }
  }, [])
  // The first `/clear` behind each message that was taken out to be edited: sent
  // anew it goes back in front of that one, or the fresh session would read it.
  const clearBehindRef = useRef(new Map<string, string | undefined>())
  const { takeOut } = heldQueue
  const takeOutToEdit = useMemo(
    () =>
      takeOut &&
      ((conversationId: string, id: string) => {
        const strip = queuedStripRef.current
        const at = strip.findIndex((row) => row.id === id)
        const clear = strip.slice(at).find((row) => isClearCommand(row.text))
        if (at >= 0) clearBehindRef.current.set(id, clear?.id)
        return takeOut(conversationId, id)
      }),
    [takeOut],
  )
  // Without a turn, a message that waits for the end of one waits for an open
  // question. Sent as a new one it would answer that, so it is edited in its
  // place, and one that was taken out before goes to the draft.
  const idleRef = useRef(true)
  idleRef.current = !isStreaming && !serverWorking
  const holdQueued = chatCaps.holdQueued ? backend.holdQueued : undefined
  // How a queued message is changed right now, for a page that comes back after a
  // reload: only the editor has it.
  const reopenedEditsRef = useRef(new Set<string>())
  /** Whether the draft is saved, files and all. */
  const saveDraftWhole = useCallback(
    async (id: string, onWords?: () => void) =>
      (await conversationsCtx?.saveDraftNow(id, undefined, onWords)) !== false,
    [conversationsCtx],
  )
  const keepingEditRef = useRef<{ id: string; timer: number } | null>(null)
  const forgetQueuedEdit = useCallback((id: string) => {
    if (keepingEditRef.current?.id === id) {
      window.clearTimeout(keepingEditRef.current.timer)
      keepingEditRef.current = null
    }
    reopenedEditsRef.current.delete(id)
    forgetEdit(id)
  }, [])
  const keepQueuedEdit = useCallback(
    (id: string, edit: QueuedEditPayload) => {
      window.clearTimeout(keepingEditRef.current?.timer)
      const timer = window.setTimeout(() => {
        const row = queuedDraftsRef.current.find((d) => d.id === id)
        const original = row
          ? { text: row.content, files: row.attachments ?? [] }
          : { text: storedOriginal(id)?.text, files: [] }
        const changed =
          edit.text.trim() !== original.text?.trim() ||
          edit.attachments.map((a) => a.id).join() !==
            original.files.map((a) => a.id).join()
        if (changed) keepEdit(conversation.id, id, edit)
        else forgetEdit(id)
      }, KEEP_EDIT_AFTER_MS)
      keepingEditRef.current = { id, timer }
    },
    [conversation.id, storedOriginal],
  )
  const queuedEdits = useQueuedEdits({
    conversationId: conversation.id,
    isPaused: useCallback(
      (id: string) => {
        const row = serverQueuedRef.current.find((r) => r.id === id)
        // Held for an edit, it can't go out in the middle of that: not when the
        // limit is over, and not when the question is answered.
        if (holdQueued) {
          // One that a reload held for the edit this page opened again goes on after it.
          // Any other that is held for an edit is somebody else's to let go.
          const own = row?.forEdit && reopenedEditsRef.current.has(id)
          return heldQueue.isHeld(id) && !row?.forLimit && !own
        }
        return (
          heldQueue.isHeld(id) || (idleRef.current && row?.afterTurn === true)
        )
      },
      [holdQueued, heldQueue.isHeld],
    ),
    holdQueued,
    editPaused: useCallback(
      (conversationId: string, id: string, payload: QueuedEditPayload) => {
        const draft = queuedDraftsRef.current.find((d) => d.id === id)
        const stored = storedOriginal(id)
        const original = draft ?? (stored && { content: stored.text })
        if (
          !backend.editQueued ||
          !original ||
          !editsInPlace(original, payload)
        )
          return undefined
        return backend
          .editQueued(conversationId, id, payload.text)
          .then((there) => {
            if (there) {
              setQueuedDrafts((drafts) =>
                drafts.map((d) =>
                  d.id === id ? { ...d, content: payload.text } : d,
                ),
              )
              setServerQueued((rows) =>
                rows.map((r) =>
                  r.id === id ? { ...r, text: payload.text } : r,
                ),
              )
            }
            return there
          })
      },
      [backend, setServerQueued, storedOriginal],
    ),
    removeQueued: takeOutToEdit,
    listQueued: backend.listQueued,
    storedOriginal,
    queuedDraftsRef,
    setQueuedDrafts,
    send: useCallback(
      (payload: QueuedEditPayload, reason: KeptReason, id: string) =>
        sendQueuedEditRef.current(payload, reason, id),
      [],
    ),
    canSend: useCallback(
      (id: string) =>
        !submitBlockedRef.current &&
        !isStopGoingOut(conversation.id) &&
        !(idleRef.current && afterTurnRef.current.has(id)),
      [conversation.id],
    ),
    keepAsDraft: useCallback(
      (
        conversationId: string,
        payload: QueuedEditPayload,
        reason: KeptReason,
        id: string,
      ) => {
        keepQueuedAsDraft(conversationId, payload, reason)
        const why = reason === 'unsure' ? 'unsure' : 'edit'
        editWentToDraft(conversationId, id, payload, why, (onWords) =>
          saveDraftWhole(conversationId, onWords),
        )
      },
      [keepQueuedAsDraft, saveDraftWhole],
    ),
    onSettled: forgetQueuedEdit,
    warn: useCallback(
      (conversationId: string, text: string) =>
        onAppendMessage(conversationId, makeSystemNotice(text, 'warn')),
      [onAppendMessage],
    ),
  })
  const heldQueued = queuedEdits.held
  // Rows taken out by the strip's Remove, hidden while the harness answers.
  const [removingQueued, setRemovingQueued] = useState<ReadonlySet<string>>(
    () => new Set(),
  )

  // Safety flush: the turn ended (the harness's finalize drain already
  // appended any leftovers server-side), so surviving drafts become
  // optimistic transcript rows that reconcile in place when events land.
  // A message the composer holds (being edited, or its edit settling) never
  // drained, also when it was taken out of the queue for that: its row stays
  // until the edit settles, and it is not shown as sent. A draft whose `queueMessage` has
  // not answered yet waits too: a rejected enqueue removes it, an accepted
  // one flushes here once the answer lands. So does one being removed, and
  // one the harness holds stays (`useHeldQueue`). One that was held and is gone may
  // have been taken out on another device: it leaves without a row, and the
  // transcript brings it if it did go out.
  const wasHeld = heldQueue.wasHeld
  useEffect(() => {
    if (!heldQueue.settled) return
    const leaving = queuedDrafts.filter(
      (d) =>
        !heldQueued.has(d.id) &&
        !pendingQueueIds.has(d.id) &&
        !removingQueued.has(d.id) &&
        !serverQueued.some((row) => row.id === d.id),
    )
    if (leaving.length === 0) return
    const flush = (gone: readonly UserMessage[]) => {
      if (gone.length === 0) return
      const flushed = new Set(gone.map((d) => d.id))
      setQueuedDrafts((drafts) => drafts.filter((d) => !flushed.has(d.id)))
      for (const draft of gone) {
        if (!wasHeld(draft.id)) onAppendMessage(conversation.id, draft)
      }
    }
    if (!backend.listQueued) return flush(leaving)
    let current = true
    backend.listQueued(conversation.id).then(
      (rows) => {
        const parked = new Set(rows.map((row) => row.id))
        if (current) flush(leaving.filter((d) => !parked.has(d.id)))
      },
      () => {
        if (current) flush(leaving)
      },
    )
    return () => {
      current = false
    }
  }, [
    backend.listQueued,
    heldQueue.settled,
    serverQueued,
    queuedDrafts,
    heldQueued,
    pendingQueueIds,
    removingQueued,
    wasHeld,
    conversation.id,
    onAppendMessage,
  ])

  // Server-side queue: while a step streams, `harness::on-message-queued`
  // events signal that another tab or a subagent/observer notification parked
  // a row — refetch `harness::status` → `queued` so the strip shows them, not
  // just this tab's drafts. One catch-up fetch on stream start covers rows
  // queued before the observer was active, and one after a reconnect
  // (`onQueuedMessage`) those of the outage; a fetch that fails is made
  // again. An idle chat reads it for what is held, and keeps only that
  // (the transcript owns everything else by then).
  // Whether `serverQueued` is what the last fetch found: not while one is
  // out, nor after one that failed. A Stop then asks for itself.
  const queueKnownRef = useRef(true)
  useEffect(() => {
    if (connectionState !== undefined && connectionState !== 'connected') {
      queueKnownRef.current = false
    }
  }, [connectionState])
  useEffect(() => {
    const listQueued = backend.listQueued
    if (!heldQueue.reads || !listQueued) return
    // Only the newest fetch counts: one from before an outage may answer
    // late, or never.
    let newest = 0
    let failures = 0
    let retry: ReturnType<typeof setTimeout> | undefined
    // The conversation id IS the engine session_id (see `sessionId` below).
    const refresh = () => {
      clearTimeout(retry)
      const mine = ++newest
      queueKnownRef.current = false
      listQueued(conversation.id, (steered) => {
        if (mine === newest) onSteered(steered)
      }).then(
        (rows) => {
          if (mine !== newest) return
          failures = 0
          queueKnownRef.current = true
          heldQueue.onRead(rows)
        },
        () => {
          if (mine !== newest) return
          if (heldQueue.givesUp(failures + 1)) {
            failures = 0
            onSteeredLost()
            return
          }
          retry = setTimeout(refresh, Math.min(1_000 * 2 ** failures, 30_000))
          failures += 1
        },
      )
    }
    refresh()
    const off = backend.onQueuedMessage?.(conversation.id, () => {
      if (!streamingIndicator) failures = 0
      refresh()
    })
    const offReturned = onEngineReturned(() => void refresh())
    return () => {
      newest += 1
      clearTimeout(retry)
      off?.()
      offReturned()
    }
  }, [
    streamingIndicator,
    heldQueue.reads,
    heldQueue.onRead,
    heldQueue.givesUp,
    onSteered,
    onSteeredLost,
    backend.listQueued,
    backend.onQueuedMessage,
    conversation.id,
  ])

  // The observers this session's agent created (the harness's durable rows,
  // owned by this session): listed in the side panel, removable, detail on
  // click. Pushed — `harness::on-observers-changed` rings on every observer
  // mutation (any tab, fires, expiry, GC) and the handler refetches the list.
  const [sessionObservers, setSessionObservers] = useState<
    SessionObserverInfo[]
  >([])
  const [observersSnapshotSessionId, setObserversSnapshotSessionId] = useState<
    string | null
  >(null)
  // Every full row this tab has EVER fetched, by observer id. When a once
  // observer fires and retires, the refetch drops it — this cache lets the
  // fired ghost keep its full args/filters/conditions after retirement.
  const seenObserversRef = useRef<Map<string, SessionObserverInfo>>(new Map())
  // The current conversation's serialized list loader. Doorbells arrive
  // at-least-once and burst on rapid fires; serialRefresh coalesces them
  // behind one in-flight read so snapshots never apply out of order.
  const observersLoaderRef = useRef<SessionObserverLoader | null>(null)
  const refreshObservers = useCallback(() => {
    observersLoaderRef.current?.refresh()
  }, [])
  useEffect(() => {
    seenObserversRef.current = new Map()
    setSessionObservers([])
    setObserversSnapshotSessionId(null)
    const listObservers = backend.listObservers
    if (!listObservers) return
    const loader = startSessionObserverLoader({
      sessionId: conversation.id,
      listObservers,
      onObserversChanged: backend.onObserversChanged,
      onSnapshot: (rows) => {
        for (const row of rows) seenObserversRef.current.set(row.id, row)
        setSessionObservers(rows)
        setObserversSnapshotSessionId(conversation.id)
      },
    })
    observersLoaderRef.current = loader
    // Catch-up for doorbells missed while hidden (throttled tab). Missed
    // doorbells across a socket outage are reseeded by the backend's
    // reconnect listener.
    const onVisible = () => {
      if (document.visibilityState === 'visible') loader.refresh()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => {
      document.removeEventListener('visibilitychange', onVisible)
      // Discard any in-flight snapshot so the old conversation's rows can't
      // land in the next conversation's state.
      loader.dispose()
      if (observersLoaderRef.current === loader)
        observersLoaderRef.current = null
    }
  }, [backend.listObservers, backend.onObserversChanged, conversation.id])

  const handleDisposeObserver = useCallback(
    async (observerId: string) => {
      try {
        await backend.disposeObserver?.(observerId, conversation.id)
        setSessionObservers((rows) => rows.filter((t) => t.id !== observerId))
      } catch (err) {
        onAppendMessage(
          conversation.id,
          makeSystemNotice(
            `could not remove the observer — ${errText(err)}`,
            'error',
          ),
        )
      }
      refreshObservers()
    },
    [backend, conversation.id, onAppendMessage, refreshObservers],
  )

  // Fired-observer history: durable `observer_fired` transcript entries (mapped
  // to system messages). Drives the panel's fired/removed ghost rows so a once
  // observer stays visible after the harness drops it from the list.
  const firedObservers = useMemo<ObserverFiredData[]>(() => {
    const out: ObserverFiredData[] = []
    for (const m of conversation.messages) {
      if (m.role === 'system' && m.kind === 'observer-fired' && m.observer) {
        out.push(m.observer)
      }
    }
    return out
  }, [conversation.messages])
  const mergedObservers = useMemo(
    () =>
      mergeFiredObservers(
        sessionObservers,
        firedObservers,
        seenObserversRef.current,
      ),
    [sessionObservers, firedObservers],
  )
  // What the observers did here, for the side panel's Observers section.
  const observerEvents = useMemo(
    () =>
      conversation.messages.filter(
        (m): m is SystemMessage =>
          m.role === 'system' && m.kind === 'observer-fired',
      ),
    [conversation.messages],
  )
  // Registration lookup for observer-fired cards: a fire record carries only
  // the observer id — the observer's conditions and lifecycle live in these rows.
  const observersById = useMemo(
    () => new Map(mergedObservers.map((t) => [t.id, t])),
    [mergedObservers],
  )

  // The strip's rows: this tab's drafts first, then server-queued rows not
  // already covered by a draft or an arrived transcript row (a stale poll
  // must not re-show a message that just drained into the chat). Only the
  // person's own rows: the harness's notices to the agent (observer fires,
  // container reports, sub-agent tasks) park in the same queue but are not
  // messages the person wrote, so they stay out of the strip and off the
  // ↑-to-edit path (`isPersonQueuedRow`).
  const queuedStrip = useMemo(
    () =>
      queuedStripRows(
        queuedDrafts,
        serverQueued,
        conversation.messages,
        heldQueue.order,
      ),
    [queuedDrafts, serverQueued, conversation.messages, heldQueue.order],
  )
  queuedStripRef.current = queuedStrip

  // The order the person last arranged (drag, arrows), by id; rows it
  // does not name keep their place after the ones it does.
  const [queueOrder, setQueueOrder] = useState<readonly string[]>([])
  const visibleQueued = useMemo(() => {
    const rows = queuedStrip.filter(
      (row) =>
        row.id === browsedQueuedId ||
        (!heldQueued.has(row.id) && !removingQueued.has(row.id)),
    )
    if (queueOrder.length === 0) return rows
    const rank = new Map(queueOrder.map((id, index) => [id, index]))
    return rows
      .map((row, index) => ({ row, index }))
      .sort(
        (a, b) =>
          (rank.get(a.row.id) ?? queueOrder.length + a.index) -
          (rank.get(b.row.id) ?? queueOrder.length + b.index),
      )
      .map(({ row }) => row)
  }, [queuedStrip, browsedQueuedId, heldQueued, removingQueued, queueOrder])
  const visibleQueuedRef = useRef(visibleQueued)
  visibleQueuedRef.current = visibleQueued
  // The strip's drag, arrows and send next: shown in the new order at once, then
  // the harness moves the row; one that already went puts the order back.
  const moveQueuedRow = useCallback(
    async (id: string, beforeId: string | null) => {
      const moveQueued = backend.moveQueued
      if (!moveQueued) return
      const conversationId = conversation.id
      const previous = visibleQueuedRef.current.map((row) => row.id)
      const without = previous.filter((rowId) => rowId !== id)
      const at = beforeId === null ? without.length : without.indexOf(beforeId)
      if (at < 0) return
      setQueueOrder([...without.slice(0, at), id, ...without.slice(at)])
      // A row open in the message box may have left the harness's queue: the
      // next one that is still in it marks the place.
      const anchor = without
        .slice(at)
        .find(
          (rowId) =>
            !heldQueued.has(rowId) ||
            serverQueued.some((row) => row.id === rowId),
        )
      let moved = false
      try {
        moved = await moveQueued(conversationId, id, anchor ?? null)
      } catch {
        moved = false
      }
      if (!moved) {
        setQueueOrder(previous)
        onAppendMessage(
          conversationId,
          makeSystemNotice(
            'that message already reached the agent, so it cannot be moved',
            'warn',
          ),
        )
      }
    },
    [
      backend.moveQueued,
      conversation.id,
      onAppendMessage,
      heldQueued,
      serverQueued,
    ],
  )
  const [cancelEditRequest, setCancelEditRequest] = useState(0)
  const sendKey = useSendKey()
  const [sendingNow, setSendingNow] = useState<ReadonlySet<string>>(
    () => new Set(),
  )
  // The strip's Send now. Everything else that waits stays as it is.
  const sendQueuedNow = useCallback(
    async (id: string) => {
      const sendQueued = backend.sendQueued
      if (!sendQueued) return
      const conversationId = conversation.id
      setSendingNow((current) => new Set(current).add(id))
      let refused: string | null = null
      const stopsBefore = stops.get(conversationId) ?? 0
      const goes = async () => {
        await modeIsSet().catch((error) => {
          refused = errText(error)
          throw error
        })
        // A Stop meanwhile is about this one too: it waits on in the queue.
        if ((stops.get(conversationId) ?? 0) !== stopsBefore) return 'held'
        return sendQueued(conversationId, id)
      }
      const sent = await goes().catch((error) => {
        // A chat whose limits the agent can't be held to: the harness says why.
        if (errorCode(error) === 'limits_not_held') refused = errText(error)
        return null
      })
      setSendingNow((current) => {
        const next = new Set(current)
        next.delete(id)
        return next
      })
      if (sent === 'next') {
        setQueueOrder([
          id,
          ...visibleQueuedRef.current
            .map((row) => row.id)
            .filter((rowId) => rowId !== id),
        ])
      }
      const notice = refused ?? sentNowNotice(sent)
      if (notice) {
        onAppendMessage(conversationId, makeSystemNotice(notice, 'warn'))
      }
    },
    [backend.sendQueued, conversation.id, modeIsSet, onAppendMessage],
  )
  // The strip's Edit asks the composer to load one message (see Composer).
  const [editQueuedRequest, setEditQueuedRequest] = useState<
    { id: string; nonce: number; edit?: QueuedEditPayload } | undefined
  >(undefined)
  // The strip's Remove: out of the harness's queue, then out of the strip.
  // A message that already reached the agent stays where it is, and says so.
  const removeQueuedRow = useCallback(
    async (id: string) => {
      const removeQueued = backend.removeQueued
      if (!removeQueued) return
      const conversationId = conversation.id
      const settle = () => {
        removals.delete(id)
        setRemovingQueued((current) => {
          if (!current.has(id)) return current
          const next = new Set(current)
          next.delete(id)
          return next
        })
      }
      setRemovingQueued((current) => new Set(current).add(id))
      let removed = false
      const removal = removeQueued(conversationId, id)
      removals.set(id, removal)
      try {
        removed = await removal
      } catch {
        settle()
        onAppendMessage(
          conversationId,
          makeSystemNotice(
            'could not tell whether that queued message was removed',
            'warn',
          ),
        )
        return
      }
      if (removed) {
        setQueuedDrafts((drafts) => drafts.filter((d) => d.id !== id))
        dropQueued(id)
      } else {
        onAppendMessage(
          conversationId,
          makeSystemNotice(
            'that message already reached the agent, so it cannot be removed',
            'warn',
          ),
        )
      }
      settle()
    },
    [backend.removeQueued, conversation.id, onAppendMessage, dropQueued],
  )

  // What a Stop takes back out of the queue (`stop-queued`): the person's
  // rows in the strip, this tab's drafts with what they carry. Read through a
  // ref so the Stop handler sees the strip as it is at the click.
  const stopPullBackRef = useRef<
    (QueuedRow & {
      draft?: UserMessage
      attachments?: Attachment[]
      canHold?: boolean
    })[]
  >([])
  stopPullBackRef.current = useMemo(() => {
    const seen = new Set<string>(queuedDrafts.map((d) => d.id))
    for (const m of conversation.messages) seen.add(m.id)
    // A message the composer holds is no longer queued; the composer keeps
    // it (a remount moves it into the draft), so Stop does not pull it back.
    // One the harness holds goes nowhere and stays.
    return [
      ...queuedDrafts
        .filter((d) => !heldQueued.has(d.id) && !heldQueue.held.has(d.id))
        .map((d) => ({
          id: d.id,
          text: d.content,
          draft: d,
          attachments: d.attachments,
          canHold: true,
        })),
      // Of one from elsewhere there are the words alone: with files it stays.
      ...serverQueued
        .filter(
          (row) =>
            !row.held &&
            row.plain !== false &&
            isPersonQueuedRow(row) &&
            !seen.has(row.id),
        )
        .map(({ id, text, canHold }) => ({ id, text, canHold })),
    ]
  }, [
    queuedDrafts,
    heldQueued,
    heldQueue.held,
    serverQueued,
    conversation.messages,
  ])

  // Delivery window: the turn stream this tab owned finished normally while
  // messages were still parked — the harness is draining them into the
  // transcript now (`serverWorking` keeps the strip mounted until each
  // drained row arrives and pops its entry). Rows read `delivering…` instead
  // of `queued` for that stretch. The flag is set only by the stream loop's
  // own clean exit — never by /compact's isStreaming toggle, a stream error,
  // or a user stop (a cancelled turn's leftovers land in the transcript
  // unreacted, so `queued` stays truthful there) — and a tab that never
  // owned the stream just keeps `queued` until the rows pop.
  const queuedStripCountRef = useRef(0)
  // Those the harness holds are not being delivered.
  const waitingCount = queuedStrip.filter((row) => !row.held).length
  queuedStripCountRef.current = waitingCount
  // Empty strip: the drain finished. GROWING strip: a fresh message parked
  // (this tab or another) — it belongs to the follow-on turn's queue, so the
  // whole strip honestly reverts to `queued`. Rows popping out (shrinking)
  // keep the flag.
  const prevStripLenRef = useRef(0)
  useEffect(() => {
    const prev = prevStripLenRef.current
    prevStripLenRef.current = waitingCount
    if (waitingCount === 0 || waitingCount > prev) {
      setDrainingQueue(false)
    }
  }, [waitingCount])

  // The conversation id IS the engine session_id (console-<uuid> for chats
  // created here). Matches iii.session.id on every span so the traces UI can
  // group by it.
  const sessionId = conversation.id
  // An archived chat's sub-agents are not listed, and still ask in it.
  const approvalConversations = conversationsCtx?.conversationRecords ??
    conversationsCtx?.conversations ?? [conversation]
  const approvalConversationsRef = useRef(approvalConversations)
  approvalConversationsRef.current = approvalConversations
  const approvalSessionMatcher = useCallback(
    (approval: {
      session_id: string
      session_metadata?: Record<string, unknown> | null
    }) =>
      approvalBelongsToConversationTree(
        approval,
        sessionId,
        approvalConversationsRef.current,
      ),
    [sessionId],
  )
  const approvalTreeRevision = approvalConversations
    .map((item) => `${item.id}:${item.parentId ?? ''}`)
    .join('|')

  // ↑/↓ browse the queued messages that can be edited (oldest→newest). The
  // composer owns navigation; ChatView just supplies the list and the id of
  // whichever is being edited (for the strip highlight).
  const queuedForEdit = useMemo(
    () =>
      editableRows(
        queuedStrip,
        queuedDrafts,
        backend.editQueued ? serverQueued : [],
        !isStreaming && !serverWorking,
      ).filter((row) => !pendingQueueIds.has(row.id)),
    [
      isStreaming,
      serverWorking,
      queuedStrip,
      queuedDrafts,
      serverQueued,
      backend.editQueued,
      pendingQueueIds,
    ],
  )

  const chatProvider = useMemo(
    () =>
      effectiveProvider(conversation, {
        catalog: modelOptions,
        lockedModel: side?.locked?.model,
      }),
    [conversation, modelOptions, side?.locked?.model],
  )

  const claudeCodeChat =
    claudeAccounts.gate === 'full' && chatProvider === CLAUDE_CODE_PROVIDER
  // A side chat keeps its lock's account (D2, D80); a sub-agent runs on its
  // conversation's. The card and the transcript's account notices offer no
  // other account then, each with its own words.
  const lockedAccount = lockedAccountOf(conversation, Boolean(side))
  // A sub-agent whose parent isn't loaded here: the parent turn's account,
  // as the verbose `harness::status` reports it.
  const parentId = conversation.parentId
  const parentLoaded = Boolean(
    parentId && listedConversations?.some((c) => c.id === parentId),
  )
  const [parentTurnAccount, setParentTurnAccount] =
    useState<TurnAccountRef | null>(null)
  const readsParentTurn =
    claudeCodeChat && lockedAccount === 'sub-agent' && !parentLoaded
  // A new turn of the sub-agent may run on another account: read again then.
  // biome-ignore lint/correctness/useExhaustiveDependencies: re-read per status change
  useEffect(() => {
    if (!readsParentTurn || !parentId) return
    let cancelled = false
    getIiiClient()
      .then((client) => getTurnStatus(client, parentId))
      .then((report) => {
        const account = report?.account
        if (!cancelled) {
          setParentTurnAccount(
            account && typeof account.id === 'string' && account.id
              ? account
              : null,
          )
        }
      })
      .catch(() => {
        // The sub-agent's own resolution stands.
      })
    return () => {
      cancelled = true
    }
  }, [readsParentTurn, parentId, conversation.status])
  // The one resolution the chip, the limit card and Details' row read.
  const accountResolution = claudeCodeChat
    ? chatAccountResolution({
        conversation,
        sideChat: Boolean(side),
        projects: chatProjects.projects,
        global: claudeAccounts.claude?.global ?? null,
        conversations: listedConversations,
        parentTurnAccount: readsParentTurn ? parentTurnAccount : null,
      })
    : null
  // The account every model surface in this chat names for Claude Code
  // (the picker's rows and trigger, the reply header): the chat's own, also
  // while the chat runs on another provider, so a switch shows where it lands.
  const modelSurfaceClaudeAccount =
    claudeAccounts.gate === 'full'
      ? (
          accountResolution ??
          chatAccountResolution({
            conversation,
            sideChat: Boolean(side),
            projects: chatProjects.projects,
            global: claudeAccounts.claude?.global ?? null,
            conversations: listedConversations,
          })
        ).account
      : null
  const providerAccounts = useProviderAccountsValue(
    ownModelList
      ? ownModels.presentProviders
      : (conversationsCtx?.presentProviders ?? NO_PROVIDERS),
    modelSurfaceClaudeAccount,
  )
  const chipAccount =
    !side && wideHeader && accountResolution?.account
      ? {
          id: accountResolution.account,
          name: claudeAccounts.nameOf(accountResolution.account),
          color:
            claudeAccounts.account(accountResolution.account)?.color ?? 'gray',
        }
      : null
  // The limit card (§4.3.4): the last turn failed with the usage limit, or
  // the conversation is idle and its account's reading is at 100 %.
  // The X writes the put-away key outside React; this re-renders to read it.
  const [limitTick, setLimitTick] = useState(0)
  const limitNow = useRelativeClock(
    claudeCodeChat || waitRecord ? limitTick : null,
  )
  const preferences = useDateTimeFormat()
  const lastFailure = useMemo(
    () => lastTurnFailure(conversation.messages),
    [conversation.messages],
  )
  const limitModel = claudeCodeChat
    ? limitCardModel({
        sessionId: conversation.id,
        failure: lastFailure,
        idle:
          !streamingIndicator &&
          !sessionHydrating &&
          conversation.status !== 'working',
        resolved: accountResolution?.account ?? null,
        account: claudeAccounts.account,
        now: limitNow,
        record: waitRecord,
      })
    : null
  // It carries on by itself: no failure, and no error. Another harness's turn ends a
  // moment before the harness says when the next try is.
  const goesOn =
    limitWait?.waits ||
    (waitRecord?.trying &&
      waitRecord.reason === 'provider_away' &&
      waitRecord.state === 'waiting')
  const shownStatus = streamingIndicator
    ? 'working'
    : goesOn
      ? 'waiting'
      : conversation.status === 'error'
        ? 'error'
        : 'ready'
  const limitCard =
    limitModel && !readOnly && !limitDismissed(conversation.id, limitModel.key)
      ? limitModel
      : null
  // The card turns to "The limit has reset" (or a reading's card goes) when
  // the window resets: render again then.
  const limitResetsAt = limitModel?.reset ? null : limitModel?.resetsAtMs
  useEffect(() => {
    if (limitResetsAt == null) return
    const wait = limitResetsAt - Date.now()
    if (wait <= 0) {
      // The record can arrive between clock ticks, already past its reset.
      setLimitTick((tick) => tick + 1)
      return
    }
    const timer = window.setTimeout(
      () => setLimitTick((tick) => tick + 1),
      Math.min(wait + 250, 2 ** 31 - 1),
    )
    return () => window.clearTimeout(timer)
  }, [limitResetsAt])
  /** Pin the conversation: `claude_account` alone, through `session::patch-meta`. */
  const pinConversationAccount = useCallback(
    async (account: string) => {
      if (conversationsCtx) {
        await conversationsCtx.setClaudeAccount(conversation.id, account)
      } else {
        await setConversationAccount(conversation.id, account)
      }
    },
    [conversationsCtx, conversation.id],
  )
  /** "Make Work the global": tmux's answer, or its refusal in the apps' words. */
  const switchGlobalAccount = useCallback(
    async (account: string) => {
      try {
        return await setGlobalAccount(account)
      } catch (err) {
        throw new Error(
          globalRefusal(
            parseAccountsError(err),
            claudeAccounts.nameOf(account),
          ),
        )
      } finally {
        void refreshClaudeAccounts()
      }
    },
    [claudeAccounts],
  )
  const newGoalFixed = chatCaps.checkGoals ? null : NOBODY_CHECKS
  const changeThisGoal = useCallback(
    async (word: GoalWord) => {
      const id = conversation.id
      const press = (goalPresses.get(id) ?? 0) + 1
      goalPresses.set(id, press)
      const stopsBefore = stops.get(id) ?? 0
      try {
        // The only word that sets the agent to work.
        if (word === 'resume') {
          if (newGoalFixed) throw new Error(newGoalFixed)
          await modeIsSet()
          // The harness dates it when it arrives: after a Stop, a Pause or a Clear that
          // came meanwhile it would set the goal going again.
          if (
            goalPresses.get(id) !== press ||
            (stops.get(id) ?? 0) !== stopsBefore
          )
            return
        }
        const now = await changeGoal(conversation.id, word)
        // The harness tells the chat of a change, and nothing when it is none.
        if (!now || now.status !== goal?.status) return
        const stands = describeGoal(now, streamingIndicator, Date.now())
        onAppendMessage(conversation.id, makeSystemNotice(stands))
      } catch (err) {
        onAppendMessage(conversation.id, makeSystemNotice(errText(err), 'warn'))
      }
    },
    [
      conversation.id,
      goal,
      modeIsSet,
      newGoalFixed,
      streamingIndicator,
      onAppendMessage,
    ],
  )

  // Switches of model or harness that did not happen. An Enter pressed while
  // one ran was meant for the other model, so it stays in the composer.
  const [failedSwitches, setFailedSwitches] = useState(0)
  const markStayed = useCallback(
    () => setFailedSwitches((count) => count + 1),
    [],
  )
  const modelSwitch = useModelSwitch({
    backend,
    sessionId: conversation.id,
    harness: harnessId,
    currentModel: effectiveModel,
    models: modelOptions,
    draft: conversation.draft === true,
    // Missing import setup blocks sending, not the selection that completes it.
    disabled:
      executionBlocked ||
      checkingImportedTurn ||
      streamingIndicator ||
      modelLocked,
    transcript: conversation.messages,
    revision: conversation.updatedAt,
    onSwitch: (model) => onUpdateModel(conversation.id, model),
    onStayed: markStayed,
    onCompacted: (switchApplied) => {
      announcer.announce(
        switchApplied
          ? 'Conversation compacted. Switching models.'
          : 'Conversation compacted. The model switch was not applied.',
      )
    },
  })
  // The person's own pick, so it is saved as one, unlike a starting model.
  const applyHarnessPick = ({ model, effort }: HarnessPick) => {
    if (model) onUpdateModel(conversation.id, model)
    if (model) onUpdateThinkingLevel(conversation.id, effort)
  }
  /* Shared live region: SR announcements for auto-accept, stop-reason
   * notices, and compaction markers route through this hook. Sighted
   * users see the same messages in the transcript; visually-impaired
   * users hear them via the polite/assertive ARIA live regions
   * rendered at the bottom of the component. */
  const announcer = useLiveAnnouncer()
  const { announce, announceAssertive } = announcer
  const noticeGoBack = useCallback(
    (text: string) => {
      onAppendMessage(conversation.id, makeSystemNotice(text, 'warn'))
      announcer.announceAssertive(text)
    },
    [conversation.id, onAppendMessage, announcer.announceAssertive],
  )
  const harnessSwitch = useHarnessSwitch({
    backend,
    sessionId: conversation.id,
    catalog: harnessCatalog,
    onSwitched: (to, pick) => {
      conversationsCtx?.setHarness(conversation.id, to)
      if (!pick) return
      // The switch clears the session's model, effort and speed, but knows
      // nothing of these; the next agent may have options of the same name.
      conversationsCtx?.setModelOptions?.(conversation.id, undefined)
      applyHarnessPick(pick)
    },
    onStayed: markStayed,
    onNotice: (text) => {
      onAppendMessage(conversation.id, makeSystemNotice(text, 'warn'))
      announcer.announceAssertive(text)
    },
  })
  const goBack = useGoBack({
    backend,
    sessionId: conversation.id,
    able:
      chatCaps.goBack &&
      harness.capabilities.go_back &&
      !side &&
      !readOnly &&
      !conversation.parentId &&
      !conversation.draft,
    working: conversation.status === 'working',
    waiting: queuedStrip.length > 0,
    messages: conversation.messages,
    onEdit: (payload) => {
      putBack(conversation.id, [{ id: 'edit-from-here', ...payload }])
      refillComposers(conversation.id)
    },
    onNotice: noticeGoBack,
  })
  // Synchronous send guard covers the check, confirmation and compaction.
  // `submit` re-checks an imported session itself, so the ref keeps the execution blocks
  // only (see `sendBlocked`), plus a model or harness switch in flight.
  const switching = modelSwitch.pending || harnessSwitch.pending
  submitBlockedRef.current = sendBlocked || switching || stopGoingOut
  // Sends that are not with the harness yet: their folder is checked, their
  // files go up. The next one waits, or it could overtake them.
  const [preparing, setPreparing] = useState(0)
  const composerBlocked =
    submitBlocked ||
    switching ||
    startingModelComing ||
    preparing > 0 ||
    stopGoingOut

  const contextWindow = useMemo(() => {
    const match = modelOptions.find((o) => o.id === effectiveModel)
    return match?.contextWindow
  }, [modelOptions, effectiveModel])

  /* All options of the model once this chat chose one; see
     `ChatStreamOptions.modelOptions`. A model without any gets `[]`, or the
     harness would carry the last one's over, and refuse them. A promise only
     while the page has not read the model's list yet: what was chosen may not
     be left out for that. */
  const sendModelOptions = useCallback(():
    | ProviderOptionSelection[]
    | undefined
    | Promise<ProviderOptionSelection[] | undefined> => {
    // An agent that keeps its options has them already (pill-options.ts).
    const chosen = optionsWithAgent ? undefined : conversation.modelOptions
    if (!chosen || !effectiveModel) return undefined
    const of = (match: ModelOption | undefined) =>
      turnModelOptions(match, {
        modelOptions: chosen,
        thinkingLevel,
        speed,
        agentProfile: conversation.agentProfile,
      })
    const match = modelOptions.find((o) => o.id === effectiveModel)
    // Read, and the model isn't in it: nothing more will come.
    const read = !catalogLoading && modelOptions.length > 0
    return match || read || !chatCaps.harnessModels
      ? of(match)
      : readHarnessModel(harnessId, effectiveModel).then(of)
  }, [
    modelOptions,
    effectiveModel,
    optionsWithAgent,
    conversation.modelOptions,
    conversation.agentProfile,
    thinkingLevel,
    speed,
    chatCaps.harnessModels,
    harnessId,
    catalogLoading,
  ])

  /* What the send path may do with an attached picture. `undefined` when the
 catalog has no row or the router said nothing — the attachment router
 treats that as "send it", so a missing capability flag never silently
 eats an image. */
  const modelVision = useMemo(() => {
    const match = modelOptions.find((o) => o.id === effectiveModel)
    return match?.supportsVision
  }, [modelOptions, effectiveModel])
  visionRef.current = { supports: modelVision, model: effectiveModel }

  /* Injected session chips (the `chat` extension slot), rendered in the
   * header's right cluster where the built-in context meter sits. A chip
   * with id `context` supersedes the estimate-based ContextUsage meter —
   * workers with real per-turn numbers own the surface. */
  const extSessionChips = useExtSessionChips()
  const hasInjectedContextChip = extSessionChips.some(
    (chip) => chip.id === 'context',
  )

  /* The context meter reads the harness's own accounting for the last
   * generate step, once the transcript is ready and again each time a turn
   * ends; the estimate inside ContextUsage only stands in before the first
   * generate. Kept across a turn so the bar does not fall back to the
   * estimate mid-stream. Keyed on the harness too: after a switch the new
   * agent has no turn yet, so the old agent's report must not stand. */
  const [contextReport, setContextReport] = useState<{
    id: string
    harness: string | undefined
    report: ContextUsageReport
  } | null>(null)
  useEffect(() => {
    const contextUsage = backend.contextUsage
    if (
      !contextUsage ||
      conversation.draft ||
      conversation.hydrated === false ||
      streamingIndicator
    )
      return
    let alive = true
    void contextUsage(conversation.id)
      .then((report) => {
        if (alive && report !== null)
          setContextReport({
            id: conversation.id,
            harness: conversation.harness,
            report,
          })
      })
      .catch(() => {})
    return () => {
      alive = false
    }
  }, [
    backend.contextUsage,
    conversation.id,
    conversation.draft,
    conversation.hydrated,
    conversation.harness,
    streamingIndicator,
  ])
  // One read for the strip and the context pane's Checklists.
  const checklists = useChecklist({
    read: backend.checklist,
    conversationId: conversation.id,
    draft: Boolean(conversation.draft),
    // The connection state too: a read lost to a drop is made again on
    // reconnect. And the harness: another harness's session carries no list.
    refreshKey: `${checklistRefreshKey(conversation.messages)}|${connectionState ?? ''}|${conversation.harness ?? ''}`,
    streaming: streamingIndicator,
  })
  const reportedContext =
    contextReport?.id === conversation.id &&
    contextReport.harness === conversation.harness
      ? contextReport.report
      : undefined
  /* Back in a long chat its provider no longer has cached: Send compacts
   * first, unless the person keeps it whole for that message. */
  const keepsHistory = useKeepsHistory(conversation.id)
  const compactionOffered = useDeadlinePassed(
    offerCompactionAt({
      setting: parseIdleCompaction(chatSettings.settings),
      canCompact: harnessControls.compact,
      idle:
        !streamingIndicator &&
        !conversation.draft &&
        !harnessBlocked &&
        browsedQueuedId === null &&
        // One that still waits would run on what this one compacts.
        queuedDrafts.length === 0 &&
        !isWaitingOnAnswer(conversation, false),
      context: reportedContext && {
        tokens: reportedContext.tokens ?? reportedContext.total,
        cacheExpiresAt: reportedContext.cacheExpiresAt,
        // The numbers are from the request; its answer can take a while.
        answeredAt: Math.max(
          reportedContext.takenAt ?? 0,
          conversation.messages.at(-1)?.createdAt ?? 0,
        ),
      },
    }),
  )
  const compactionRef = useRef({ offered: false, keep: false })
  compactionRef.current = { offered: compactionOffered, keep: keepsHistory }
  // The row the side panel and a worker's chip read, so that no two of them
  // show different numbers while a turn runs.
  const liveContext = useContextSnapshot(
    conversation,
    realBackend && !hasInjectedContextChip && !conversation.draft,
  )
  // An empty chat has nothing to count, whoever draws the meter. One without
  // rows but with a report keeps it.
  const hasContext =
    conversation.messages.length > 0 || reportedContext !== undefined
  const sessionChips = useMemo(() => {
    const shown = extSessionChips.filter(
      (chip) => chip.id !== 'context' || hasContext,
    )
    if (shown.length === 0) return null
    return shown.sort(compareChips).map((chip) => {
      const Chip = chip.render
      return (
        <Chip
          key={chip.id}
          sessionId={conversation.id}
          modelId={effectiveModel ?? undefined}
          contextWindow={contextWindow}
          isStreaming={streamingIndicator}
        />
      )
    })
  }, [
    extSessionChips,
    hasContext,
    conversation.id,
    effectiveModel,
    contextWindow,
    streamingIndicator,
  ])
  /* Auto-compact (chat-projects phase 3, D164): the setting chain as the
   * engine resolves it (conversation, project, global; a side chat follows
   * its conversation, read from the engine when it isn't loaded here),
   * measured on the last reported `usable`. The meter's tick, its line and
   * the header chip read this one value between turns; while a turn runs
   * they read the value the turn froze, as the harness does. */
  const sideChatParent = useSideChatParent({
    conversation,
    conversations: listedConversations,
    enabled: chatCaps.autocompact || chatCaps.projects,
  })
  // As the harness tells the project: a side chat goes by its conversation's,
  // and a folder decides only for a chat without a choice.
  const homeProjectId = (
    listedConversations?.find((c) => c.id === sideChatParentId(conversation)) ??
    sideChatParent ??
    conversation
  ).projectId
  const chatSkills = useChatSkills({
    chatId: conversation.id,
    project: homeProjectId
      ? (chatProjects.projects.find((p) => p.id === homeProjectId) ?? null)
      : folderProject,
    agentObeys: harnessControls.tools_off === true,
    enabled: realBackend,
    warn: (text) =>
      onAppendMessage(conversation.id, makeSystemNotice(text, 'warn')),
  })
  const chatSkillsRef = useRef(chatSkills)
  chatSkillsRef.current = chatSkills
  const resolvedAutocompact = chatCaps.autocompact
    ? conversationAutocompact({
        conversation,
        projects: chatProjects.projects,
        global: chatSettings.autocompact,
        conversations: listedConversations,
        parent: sideChatParent,
      })
    : null
  const autocompact = useTurnAutocompact({
    sessionId: conversation.id,
    running: chatCaps.autocompact && streamingIndicator && !conversation.draft,
    between: resolvedAutocompact
      ? {
          effective: effectiveTokens(
            resolvedAutocompact.tokens,
            reportedContext?.usable,
          ),
          rule: resolvedAutocompact.rule,
        }
      : null,
    observe: backend.onTurnAutocompact,
  })
  // The chip is for wide surfaces only (D138), like the account chip.
  const chipAutocompact =
    !side && wideHeader && autocompact?.effective != null
      ? autocompact.effective
      : null

  /* Injected turn summaries live beside the composer rather than in the
   * transcript. Workers own their data and subscribe by session id; the host
   * only gives them the active turn state. */
  const extSessionTurnSummaries = useExtSessionTurnSummaries()
  const sessionTurnSummaries = useMemo(() => {
    if (extSessionTurnSummaries.length === 0) return null
    return [...extSessionTurnSummaries].sort(compareChips).map((summary) => {
      const Summary = summary.render
      return (
        <div key={summary.id} className="chat-turn-summary-presence">
          <div className="chat-turn-summary-presence-inner">
            <Summary
              sessionId={conversation.id}
              isStreaming={streamingIndicator}
            />
          </div>
        </div>
      )
    })
  }, [extSessionTurnSummaries, conversation.id, streamingIndicator])

  // Worker settings for this session, beside the model picker (or, placed in
  // the project strip, after the folder). Writes go through the console's own
  // metadata writer (never the worker's), so they cannot race the
  // model/thinking writes and apply from the next turn on.
  const extComposerControls = useExtComposerControls()
  const setSessionMetadata = conversationsCtx?.setSessionMetadata
  // The same test as `agentPicker` below: without the picker, `agent` controls sit in the Options list.
  const hasAgentPicker = !!conversationsCtx && !side
  const composerControls = useMemo(() => {
    if (!setSessionMetadata) return null
    // The judge worker's picker appears only once its hub runs; until then
    // the Judge row offers to set one up, so there is always a way in.
    const controls: ComposerControlRegistration[] = [
      ...[...extComposerControls].sort(compareChips),
    ]
    if (
      backend.id === 'real' &&
      !controls.some((control) => control.id === JUDGE_CONTROL_ID)
    ) {
      controls.push(JUDGE_SETUP_CONTROL)
    }
    if (controls.length === 0) return null
    const metadata = conversation.sessionMetadata ?? {}
    const setMetadata = (patch: Record<string, unknown>) =>
      setSessionMetadata(conversation.id, patch)
    return composerControlNodes(
      controls,
      {
        sessionId: conversation.id,
        isStreaming: streamingIndicator,
        metadata,
        setMetadata,
        workingDir: conversationWorkingDir,
        locked: streamingIndicator || harnessBlocked,
        agentProfile: conversation.agentProfile,
      },
      hasAgentPicker,
    )
  }, [
    extComposerControls,
    setSessionMetadata,
    backend.id,
    conversation.id,
    conversation.sessionMetadata,
    conversation.agentProfile,
    conversationWorkingDir,
    streamingIndicator,
    harnessBlocked,
    hasAgentPicker,
  ])

  const extComposerActions = useExtComposerActions()
  /* A worker's composer action may bring a palette row and a key (the voice
   * worker's Dictate). They join this pane's commands, so the key fires only
   * while focus is in this chat and the palette lists them as `Chat: …`. */
  useEffect(() => {
    if (!commands) return
    const rows = extComposerActions
      .filter((action) => action.command)
      .map((action) => ({ id: `action-${action.id}`, ...action.command! }))
    if (rows.length === 0) return
    return commands.register(rows)
  }, [commands, extComposerActions])

  /* The mic is always there: until the voice worker's own registers (a new
   * stack has no voice worker), the ADE's stand-in offers to set voice up. */
  const composerActions = useMemo(() => {
    const nodes = [...extComposerActions].sort(compareChips).map((action) => {
      const Action = action.render
      return (
        <Action
          key={action.id}
          sessionId={conversation.id}
          isStreaming={streamingIndicator}
        />
      )
    })
    if (!extComposerActions.some((action) => action.id === VOICE_ACTION_ID)) {
      nodes.unshift(<VoiceSetupMic key="voice-setup" />)
    }
    return nodes
  }, [extComposerActions, conversation.id, streamingIndicator])

  forkStartedRef.current = () => announcer.announce('Forking this chat')
  forkFailedRef.current = (why) => {
    onAppendMessage(conversation.id, makeSystemNotice(why, 'error'))
    announcer.announceAssertive(why)
  }
  useAnnounceReply({
    chat: conversation.id,
    loaded: conversation.hydrated !== false,
    working: isStreaming || serverWorking,
    failed:
      stopRequested ||
      conversation.status === 'error' ||
      conversation.statusReason === 'stopped',
    messages: conversation.messages,
    agentName: conversation.agentProfile?.name,
    announce: announcer.announce,
  })
  const announcedApprovalIdsRef = useRef(new Set<string>())

  // A call whose card the harness holds is answered on that card alone:
  // nothing said of it may reach the approval gate.
  const refuseHeld = useCallback(
    (functionCallId: string) => {
      if (heldCalls.has(functionCallId)) {
        throw new Error('Answer this call on its own card.')
      }
    },
    [heldCalls],
  )

  /* Wrap the backend's resolver in a stable callback so MessageList
   * row-level memoization isn't broken by a fresh lambda identity on
   * every render, and so the auto-accept hook's deps don't shift
   * every render. */
  const resolveApproval = useMemo(() => {
    const fn = backend.resolveApproval
    if (!fn) return undefined
    return async (
      sessionId: string,
      functionCallId: string,
      decision: 'allow' | 'deny',
      namespace?: string,
    ) => {
      refuseHeld(functionCallId)
      await fn(sessionId, functionCallId, decision, { namespace })
    }
  }, [backend, refuseHeld])

  useEffect(() => {
    for (const message of shownMessages) {
      if (message.role !== 'function-call' || !message.functionCallId) continue
      const id = message.functionCallId
      if (!heldCalls.has(id) || announcedApprovalIdsRef.current.has(id)) {
        continue
      }
      announcedApprovalIdsRef.current.add(id)
      announcer.announceAssertive(
        actionRequiredText(message.functionId, message.namespace),
      )
    }
  }, [shownMessages, heldCalls, announcer.announceAssertive])
  // An unsent chat nobody touched starts on the model set for new chats. A
  // message sent meanwhile waits for it.
  const askingStart = useNewChatStart({
    chat:
      realBackend &&
      conversationsCtx &&
      conversation.draft &&
      !side &&
      conversation.messages.length === 0 &&
      conversation.seatedBy !== 'picked' &&
      !conversation.agentProfile?.model
        ? {
            id: conversation.id,
            projectId: conversation.noProject
              ? NO_PROJECT
              : (conversation.projectId ?? undefined),
            root: conversation.workingDir ?? undefined,
            profile: conversation.agentProfile?.id,
            seated: conversation.seatedBy === 'default',
          }
        : null,
    settings: chatSettings,
    projects: chatProjects,
    catalog: harnessCatalog,
    seat: conversationsCtx?.seatNewChat ?? NO_SEAT,
  })

  // What this chat really runs on; `harnessId` is iii's in a side chat, which
  // runs on its parent's harness.
  const runsOn = harnessUi
    ? harnessId
    : (conversation.harness ?? DEFAULT_HARNESS_ID)
  const onClaudeCode = realBackend && runsOn === CLAUDE_CODE_HARNESS_ID
  const claude = useClaudePermissionMode(
    onClaudeCode && conversation.draft !== true ? conversation.id : null,
    `${streamingIndicator}:${conversation.messages.length}`,
    backend.onAskChanged,
  )
  // A side chat runs by its conversation's project of today, not by the one it
  // was copied with.
  const sideOf = sideChatOf(conversation)
  const main = sideOf
    ? (listedConversations?.find(({ id }) => id === sideOf) ?? sideChatParent)
    : null
  const ruledBy = (main ?? conversation).projectId
  const rulingProject =
    chatProjects.projects.find((project) => project.id === ruledBy) ?? null
  const consultsAChat = sideChatConsults(conversation)
  const permissionNote = useMemo(() => {
    if (onClaudeCode) {
      const inProject = ruledBy && ruledBy !== NO_PROJECT
      // A sub-agent never skips by a setting; its worker's word counts alone.
      const skips = conversation.parentId
        ? null
        : settingSkips(
            // Not read yet, or not readable: its own setting may say "off".
            inProject &&
              !rulingProject &&
              (!chatProjects.loaded || chatProjects.error !== null)
              ? undefined
              : rulingProject,
            chatSettings.claudeCode?.skipPermissions ?? null,
          )
      return claudeCodePermissions(
        claude.mode,
        skips,
        conversation.parentId ? null : projectDecides(rulingProject),
        claude.limited,
      )
    }
    if (
      !realBackend ||
      runsOn !== DEFAULT_HARNESS_ID ||
      conversationsCtx?.approvalGateMissing !== true
    )
      return null
    return consultsAChat
      ? asItsChat(projectDecides(rulingProject))
      : NO_APPROVAL_WORKER
  }, [
    onClaudeCode,
    claude.mode,
    claude.limited,
    consultsAChat,
    rulingProject,
    chatProjects.loaded,
    chatProjects.error,
    chatSettings.claudeCode,
    ruledBy,
    conversation.parentId,
    realBackend,
    runsOn,
    conversationsCtx?.approvalGateMissing,
  ])

  const handleApprovalEvent = useCallback(
    (event: ApprovalStreamEvent) => {
      if (event.kind === 'fcall-start') {
        const message: FunctionCallMessage = {
          id: uid(),
          role: 'function-call',
          functionId: event.functionId,
          input: event.input,
          inputExcerpt: true,
          running: false,
          pendingApproval: true,
          functionCallId: event.functionCallId,
          sessionId: event.sessionId,
          namespace: event.namespace,
          calledNamespace: event.calledNamespace,
          eachTime: event.eachTime,
          described: event.described,
          filesystemAccess: event.filesystemAccess,
          turnId: event.turnId,
          createdAt: event.pendingAt ?? Date.now(),
        }
        // Delivered after the call already ran (unordered against the
        // transcript's events): the prompt must not reopen.
        const place = placeOfWaitingCall(
          messagesRef.current,
          message,
          sessionId,
        )
        if (place?.over) return
        const announcementId = event.functionCallId
          ? callKey(event.sessionId ?? sessionId, event.functionCallId)
          : message.id
        if (!announcedApprovalIdsRef.current.has(announcementId)) {
          announcedApprovalIdsRef.current.add(announcementId)
          announcer.announceAssertive(
            actionRequiredText(
              event.functionId,
              event.namespace,
              event.filesystemAccess?.requestedRoot,
            ),
          )
        }
        if (!place) {
          // Lands on the call's row should it have one by then.
          onAppendMessage(conversation.id, message)
          return
        }
        const held = messagesRef.current[place.at].id
        onPatchMessage(conversation.id, held, (row) => ({
          pendingApproval: true,
          running: false,
          ...heldCall(event, row as FunctionCallMessage),
          functionCallId: event.functionCallId,
          sessionId: event.sessionId,
          namespace: event.namespace,
          ...(event.calledNamespace
            ? { calledNamespace: event.calledNamespace }
            : {}),
          eachTime: event.eachTime,
          described: event.described,
          filesystemAccess: event.filesystemAccess,
        }))
        return
      }

      if (event.kind === 'approvals-listed') {
        // Decided or stopped where this chat didn't hear of it.
        for (const row of rowsNoLongerHeld(
          messagesRef.current,
          event.held,
          sessionId,
        ))
          onPatchMessage(conversation.id, row.id, { pendingApproval: false })
        return
      }

      // The last row with this id, one that waits before any other.
      const rows = messagesRef.current.filter(
        (message): message is FunctionCallMessage =>
          message.role === 'function-call' &&
          message.functionCallId === event.functionCallId &&
          (message.sessionId ?? sessionId) === (event.sessionId ?? sessionId),
      )
      const existing =
        rows.filter((row) => row.pendingApproval).at(-1) ?? rows.at(-1)
      announcedApprovalIdsRef.current.delete(
        callKey(event.sessionId ?? sessionId, event.functionCallId),
      )
      if (existing) {
        onPatchMessage(conversation.id, existing.id, {
          pendingApproval: false,
          // A release delivered late, or twice, after the result landed
          // would otherwise leave the card spinning until the turn ends.
          ...(event.running && !isCallSettled(existing)
            ? { running: true }
            : {}),
        })
      }
    },
    [
      announcer.announceAssertive,
      conversation.id,
      onAppendMessage,
      onPatchMessage,
      sessionId,
    ],
  )

  // Subagent approvals may arrive after the parent `harness::spawn` turn has
  // completed. Keep this watcher alive for the selected conversation, with a
  // catch-up read whenever its child-session tree changes. A read transcript
  // doesn't say which calls wait, so the gate is asked again after each read.
  const approvalRefreshKey = `${conversation.hydrated !== false}|${approvalTreeRevision}`
  useEffect(() => {
    const watchApprovals = backend.watchApprovals
    if (!approvalEnabled || !watchApprovals) return
    return watchApprovals(
      {
        sessionId,
        approvalGateAvailable: approvalEnabled,
        approvalSessionMatcher,
        refreshKey: approvalRefreshKey,
      },
      handleApprovalEvent,
    )
  }, [
    approvalEnabled,
    approvalSessionMatcher,
    approvalRefreshKey,
    backend.watchApprovals,
    handleApprovalEvent,
    sessionId,
  ])

  // The stack's default folder, resolved once (cached page-wide): pre-fills
  // fresh drafts below and keeps the launch folder selectable after a chat
  // re-scopes elsewhere.
  const [defaultWorkingDir, setDefaultWorkingDir] = useState<string | null>(
    null,
  )
  // The default comes from the harness, which a starting stack brings up
  // last: both lookups below run again once it is there, so a page opened
  // early still starts new chats in the project folder. Its worker shows up
  // before its functions register, so they also run again when the folder
  // catalogue (registered with `harness::filesystem::info`) arrives.
  const harnessReady = conversationsCtx
    ? isHarnessAvailable(conversationsCtx.harnessStatus)
    : false
  const harnessFolders = chatCaps.folders
  // biome-ignore lint/correctness/useExhaustiveDependencies: harnessFolders re-runs the lookup once the harness's functions register.
  useEffect(() => {
    if (!workingDirEnabled || !harnessReady) return
    let cancelled = false
    void fetchDefaultWorkingDir().then((dir) => {
      if (!cancelled) setDefaultWorkingDir(dir)
    })
    return () => {
      cancelled = true
    }
  }, [workingDirEnabled, harnessReady, harnessFolders])

  // Default a fresh draft to the last-used harness project (the catalog in
  // data/harness-projects.json), falling back to the stack's launch dir
  // (MOT-3897) when nothing was ever picked. Shell-validated, set only while
  // the chat is still an untouched draft (prefillWorkingDir re-checks under
  // the patch so an explicit pick or the first send racing this fetch wins).
  // Visible immediately in the picker chip — a default, not a silent one.
  const prefillWorkingDir = conversationsCtx?.prefillWorkingDir
  // The draft whose lookup has answered, whatever it found.
  const [folderLookedUpFor, setFolderLookedUpFor] = useState<string | null>(
    null,
  )
  useEffect(() => {
    if (!workingDirEnabled || !harnessReady || !prefillWorkingDir) return
    if (!startsHere || conversation.workingDir != null) return
    // The last new chat here had "No project": this one starts so too.
    if (arrived && loadNewChatNoProject()) return
    // Until they are read, nobody knows whether the folder is being cloned.
    if (projectsPending) return
    let cancelled = false
    const projectCloningTo = (folder: string) =>
      projectsRef.current.find(
        ({ clone, folders }) => clone !== undefined && folders.includes(folder),
      )
    void fetchNewChatWorkingDir(
      (folder) => projectCloningTo(folder) !== undefined,
    )
      .catch(() => null)
      .then((dir) => {
        if (cancelled) return
        if (dir && arrived) startArrived(conversation.id, { workingDir: dir })
        else if (dir)
          prefillWorkingDir(conversation.id, dir, projectCloningTo(dir)?.id)
        // Before the harness's functions are there nothing can be found: the
        // lookup runs again with them, and only then has it answered.
        if (dir || harnessFolders) setFolderLookedUpFor(conversation.id)
      })
    return () => {
      cancelled = true
    }
  }, [
    workingDirEnabled,
    harnessReady,
    harnessFolders,
    projectsPending,
    prefillWorkingDir,
    startArrived,
    startsHere,
    arrived,
    conversation.workingDir,
    conversation.id,
  ])

  const draftFolderPending =
    conversation.draft === true &&
    !conversation.workingDir &&
    !conversation.noProject &&
    prefillWorkingDir !== undefined &&
    (workingDirPending ||
      (workingDirEnabled && folderLookedUpFor !== conversation.id))

  // A chat whose folder is gone is never moved to another one behind the
  // person's back: its next message would work in the wrong place. Only a new
  // chat, which has none of its own yet, takes the default. `undefined` tells
  // the caller the folder is missing.
  // Nor is a chat with a worktree, its own or another chat's.
  const keepMissingWorkingDir =
    !conversation.draft || conversation.keepFolder === true
  const [missingDir, setMissingDir] = useState<string | null>(null)
  const missingDirRef = useRef<string | null>(null)
  /** Counts the folders somebody chose: an older check says nothing then, also
   * about the same folder, made again. */
  const folderChoiceRef = useRef(0)
  const folderMissing =
    missingDir !== null && missingDir === conversation.workingDir
  const reconcileWorkingDir = useCallback(
    (dir: string): Promise<string | null | undefined> => {
      const active = workingDirActivationRef.current
      // A new chat's first send goes by a new chat's rule, also when the chat
      // has become a started one meanwhile and is being checked as that.
      if (active?.path === dir && active.keeps === keepMissingWorkingDir)
        return active.promise

      const token = Symbol(dir)
      const choice = folderChoiceRef.current
      setWorkingDirResolving(true)
      const promise = activateWorkingDir(dir)
        .then((result) => {
          if (
            workingDirRef.current !== dir ||
            folderChoiceRef.current !== choice
          )
            return workingDirRef.current

          // Confirmed gone: a send that waited for this check does not go to
          // another folder by itself.
          if (
            result.status === 'recovered' ||
            (result.status === 'unavailable' && result.missing)
          ) {
            setHeldSendDrops((count) => count + 1)
          }
          // A send stops here, a new chat's only without a default folder to
          // start in. A check without an answer changes nothing, so a folder
          // known to be gone stays gone.
          if (
            result.status === 'recovered'
              ? keepMissingWorkingDir || result.path === null
              : result.status === 'unavailable' &&
                (result.missing || missingDirRef.current === dir)
          ) {
            setFolderProblem(null)
            missingDirRef.current = dir
            setMissingDir(dir)
            return undefined
          }
          if (result.status === 'valid') {
            missingDirRef.current = null
            setMissingDir(null)
          }
          const next = result.path
          if (result.status === 'unavailable') {
            setFolderProblem({
              dir,
              message: "This folder can't be reached.",
            })
            return next
          }
          setFolderProblem(null)
          if (result.status === 'recovered') setDefaultWorkingDir(next)
          if (next !== null) void syncEditorWorkspace(next)
          if (result.status === 'recovered' || next !== dir) {
            workingDirRef.current = next
            onUpdateWorkingDir(
              conversation.id,
              next,
              ...(conversation.keepFolder
                ? [{ keep: true, remember: false }]
                : conversation.ownWorktree
                  ? [{ ownWorktree: true, remember: false }]
                  : []),
            )
          }
          // Only a new chat's first message gets here with a folder that is
          // gone, and what showed the folder goes with that message.
          if (result.status === 'recovered') {
            onAppendMessage(
              conversation.id,
              makeWorkingDirNotice({
                path: next,
                previousPath: dir,
                cause: 'recovered',
              }),
            )
          }
          return next
        })
        .finally(() => {
          if (workingDirActivationRef.current?.token !== token) return
          workingDirActivationRef.current = null
          setWorkingDirResolving(false)
        })
      workingDirActivationRef.current = {
        path: dir,
        keeps: keepMissingWorkingDir,
        token,
        promise,
      }
      return promise
    },
    [
      conversation.id,
      keepMissingWorkingDir,
      onAppendMessage,
      onUpdateWorkingDir,
      conversation.keepFolder,
      conversation.ownWorktree,
    ],
  )

  // A worktree that was cleaned up, or deleted by hand, comes back from its
  // branch: at the next message, or when asked to.
  const [lostWorktree, setLostWorktree] = useState<{
    dir: string
    branch: string
  } | null>(null)
  useEffect(() => {
    if (!missingDir) return
    let live = true
    void restorableBranch(missingDir).then((branch) => {
      if (live) setLostWorktree(branch ? { dir: missingDir, branch } : null)
    })
    return () => {
      live = false
    }
  }, [missingDir])
  /** The folder the chat goes on in, or `undefined` when it stays gone. */
  const bringWorktreeBack = useCallback(
    async (dir: string): Promise<string | null | undefined> => {
      setWorkingDirResolving(true)
      try {
        const made = await restoreWorktree(dir)
        if (!made) return undefined
        let folder = await reconcileWorkingDir(dir)
        if (folder === undefined) {
          // Its branch has no such subfolder any more. A side chat works where
          // the harness holds it, and nowhere else.
          if (side?.locked) return undefined
          folder = made.folder
          workingDirRef.current = folder
          onUpdateWorkingDir(conversation.id, folder)
          void syncEditorWorkspace(folder)
        }
        const said = [
          `this chat's worktree is back: ${folder}, on branch ${made.branch}.`,
        ]
        if (made.note) said.push(made.note)
        onAppendMessage(conversation.id, makeSystemNotice(said.join(' ')))
        return folder
      } catch (err) {
        onAppendMessage(
          conversation.id,
          makeSystemNotice(
            `this chat's worktree could not be brought back: ${errMsg(err)}`,
            'warn',
          ),
        )
        return undefined
      } finally {
        setWorkingDirResolving(false)
      }
    },
    [
      conversation.id,
      onAppendMessage,
      onUpdateWorkingDir,
      reconcileWorkingDir,
      side?.locked,
    ],
  )

  /** The folder a turn may start in, looked at first. A known gone one stays
 so without a worker to look; `undefined` means it is gone for good. */
  const folderForSend = useCallback(
    async (dir: string) => {
      if (!workingDirEnabled && missingDirRef.current !== dir) return dir
      const found = await reconcileWorkingDir(dir)
      return found === undefined ? await bringWorktreeBack(dir) : found
    },
    [bringWorktreeBack, reconcileWorkingDir, workingDirEnabled],
  )

  // Temporary Harness projects can disappear between turns. Reconcile only
  // the conversation's current scope; per-turn filesystem metadata remains
  // bound to the original path for historical review.
  // A sub-agent's folder is its spawn's (often a run worktree removed when
  // the run ends): opening the chat only shows it, never moves it to the
  // default project. A send still reconciles, like any chat.
  useEffect(() => {
    if (!workingDirEnabled || conversation.draft || streamingIndicator) return
    if (
      conversation.parentId ||
      conversation.keepFolder ||
      awaitsClone ||
      projectsPending
    )
      return
    const dir = conversation.workingDir
    if (!dir) return
    void reconcileWorkingDir(dir)
  }, [
    workingDirEnabled,
    awaitsClone,
    projectsPending,
    conversation.draft,
    conversation.parentId,
    conversation.keepFolder,
    conversation.workingDir,
    streamingIndicator,
    reconcileWorkingDir,
  ])

  // The worktrees tab, claim/release, and the landed / land-blocked live
  // events all require the optional `worktree` worker; gate the whole surface
  // on its presence like shell above.
  const worktreeEnabled =
    backend.id === 'real' &&
    (conversationsCtx ? conversationsCtx.worktreeAvailable : false)

  const { approveAlways: approveAlwaysHere, setMode } = approvalSettings
  const handleAlwaysAllow = useMemo(() => {
    const resolveFn = backend.resolveApproval
    if (!resolveFn) return undefined
    return async (
      sId: string,
      functionCallId: string,
      functionId: string,
      namespace?: string,
    ) => {
      refuseHeld(functionCallId)
      // The gate reads the grants of the chat that made the call, and that can
      // be a sub-agent's.
      if (sId === sessionId) await approveAlwaysHere(functionId, namespace)
      else await approveAlways(sId, functionId, namespace)
      await resolveFn(sId, functionCallId, 'allow', { namespace })
      announce(approvedAlwaysText(functionId, namespace))
    }
  }, [backend, approveAlwaysHere, announce, refuseHeld, sessionId])

  const filesystemGrants = useFilesystemGrants(sessionId)
  const addFilesystemGrant = filesystemGrants.addOptimistic
  const [filesystemDialogOpen, setFilesystemDialogOpen] = useState(false)
  const handleManageFilesystemAccess = useCallback(() => {
    setFilesystemDialogOpen(true)
  }, [])

  const handleFilesystemResolve = useMemo(() => {
    const resolveFn = backend.resolveApproval
    if (!resolveFn) return undefined
    return async (
      sId: string,
      functionCallId: string,
      action: FilesystemAccessAction,
      namespace?: string,
    ) => {
      const requestedRoot = messagesRef.current.find(
        (m): m is FunctionCallMessage =>
          m.role === 'function-call' &&
          m.functionCallId === functionCallId &&
          m.pendingApproval === true &&
          (m.sessionId ?? sId) === sId,
      )?.filesystemAccess?.requestedRoot

      if (action === 'deny') {
        await resolveFn(sId, functionCallId, 'deny')
        announce(
          filesystemDecisionText(
            requestedRoot
              ? `denied filesystem access to ${requestedRoot}`
              : 'denied filesystem access',
            namespace,
          ),
        )
        return
      }

      await resolveFn(sId, functionCallId, 'allow', {
        accessDuration: action,
        namespace,
      })
      if (requestedRoot && (action === 'session' || action === 'always')) {
        addFilesystemGrant(requestedRoot)
      }
      if (requestedRoot) {
        announce(
          filesystemDecisionText(
            action === 'session'
              ? `allowed ${requestedRoot} for this session`
              : action === 'always'
                ? `permanently allowed ${requestedRoot}`
                : `allowed ${requestedRoot} for this call`,
            namespace,
          ),
        )
      }
    }
  }, [backend, announce, addFilesystemGrant])

  const ensureSession = conversationsCtx?.ensureSession

  // Composer draft persistence: the live text is recorded per conversation
  // (and, for server-backed sessions, saved through the debounced
  // `session::set-draft`) so a page refresh restores what was typed.
  // `getDraftText` already falls back to the meta-restored value — no `??`
  // here, or a known-emptied draft (sent message) would resurrect the stale
  // boot snapshot on switch-back. The direct read covers ctx-less mounts
  // (Storybook).
  const composerInitialText = conversationsCtx
    ? conversationsCtx.getDraftText(conversation.id)
    : conversation.draftText
  // What came back into the composer was sent from there, or thrown away.
  const onDraftChange = useCallback(() => {
    const id = conversation.id
    const empty =
      !conversationsCtx?.getDraftText(id)?.trim() &&
      !conversationsCtx?.getDraftAttachments(id)?.length
    if (empty) composerEmptied(id)
  }, [conversationsCtx, conversation.id])
  const workingRef = useRef(false)
  /** Sends that aren't through yet: before the turn, files go up first. */
  const sendsRef = useRef(0)
  workingRef.current = isStreaming || serverWorking
  const waitsOnObserver = (chat: Conversation) =>
    isWaitingOnObserver({ ...chat, waitingOn: observerWaiting?.get(chat.id) })
  /** Something still goes on here that the next message belongs to. */
  const owesWork = () =>
    workingRef.current ||
    sendsRef.current > 0 ||
    turnDrafts.has(conversation.id) ||
    queuedStripCountRef.current > 0 ||
    waitsOnObserver(conversation) ||
    collectSubagentDescendants(
      conversationsCtx?.conversations ?? [],
      conversation.id,
    ).descendants.some(
      ({ conversation: child }) =>
        child.status === 'working' || waitsOnObserver(child),
    )
  const owesWorkRef = useRef(owesWork)
  owesWorkRef.current = owesWork
  // The claimed words that are a message even when they read like a command.
  const messageRef = useRef<string | null>(null)
  // What the composer held last. It first reports a restored draft itself,
  // maybe in other Markdown marks (`* a` as `- a`), which don't count there.
  const heldTextRef = useRef({
    text: composerInitialText ?? '',
    restored: Boolean(composerInitialText),
  })
  // biome-ignore lint/correctness/useExhaustiveDependencies: only a new composer takes the draft as it is now.
  useLayoutEffect(() => {
    composerWordsRef.current = composerInitialText ?? ''
  }, [conversation.id, composerGeneration])
  // Stable handlers act on this draw's chat, also late ones (a file still being
  // read): whoever shows a ChatView keys it by the chat's id.
  const handleComposerTextChange = useStableCallback((text: string) => {
    // Edited, the words are the person's again and can be a command.
    messageRef.current = null
    const { text: before, restored } = heldTextRef.current
    heldTextRef.current = { text, restored: false }
    if (
      onUsed &&
      (restored ? withoutMarks(text) !== withoutMarks(before) : text !== before)
    )
      onUsed()
    composerWordsRef.current = text
    const files = conversationsCtx?.getDraftAttachments(conversation.id)
    if (!text.trim() && !files?.length) turnDrafts.delete(conversation.id)
    else if (text.trim() && workingRef.current) turnDrafts.add(conversation.id)
    conversationsCtx?.setDraftText(conversation.id, text)
    onDraftChange()
  })
  const noteFirstMessage = useCallback(
    (sent: Omit<FirstMessage, 'folder'>) =>
      rememberAsked({ ...sent, folder: conversation.workingDir ?? null }),
    [conversation.workingDir],
  )
  const claimComposerSend = useCallback(() => {
    const message = draftSendIsMessage(conversation.id)
    const text = claimDraftSend(conversation.id)
    messageRef.current = message ? (text ?? null) : null
    return text
  }, [conversation.id])
  // The chips follow the same route as the text. The composer is remounted
  // per conversation (ChatPanel keys this view), so without the seed every
  // switch dropped them — the reported bug. `getDraftAttachments` falls back
  // to the meta-restored list itself; no `??` here for the same reason as
  // the text above.
  const composerInitialAttachments = conversationsCtx
    ? conversationsCtx.getDraftAttachments(conversation.id)
    : conversation.draftAttachments
  const readDraft = useStableCallback(() => ({
    text: conversationsCtx?.getDraftText(conversation.id) ?? '',
    attachments: conversationsCtx?.getDraftAttachments(conversation.id) ?? [],
  }))
  const storedDraft = conversationsCtx ? readDraft : undefined
  const handleComposerAttachmentsChange = useCallback(
    (attachments: Attachment[], change: DraftAttachmentChange) => {
      if (change.reason === 'attach' && workingRef.current)
        turnDrafts.add(conversation.id)
      else if (
        attachments.length === 0 &&
        !conversationsCtx?.getDraftText(conversation.id)?.trim()
      )
        turnDrafts.delete(conversation.id)
      if (change.reason !== 'hydrate') onUsed?.()
      if (composerGeneration === composerGenerationRef.current) {
        conversationsCtx?.setDraftAttachments(
          conversation.id,
          attachments,
          change,
        )
        onDraftChange()
        return
      }
      const all = withLateFiles(
        conversationsCtx?.getDraftAttachments(conversation.id) ?? [],
        attachments,
      )
      if (!all) return
      conversationsCtx?.setDraftAttachments(conversation.id, all, change)
      refillComposers(conversation.id)
      onDraftChange()
    },
    [
      conversationsCtx,
      conversation.id,
      composerGeneration,
      onUsed,
      onDraftChange,
    ],
  )
  // Chips restored from a parked draft arrive as name/type/size only. Fetch
  // their bytes in the background and rebuild the `File` (and thumbnail) so a
  // send expands them exactly like a fresh pick; the chips show at once, and
  // one that cannot be fetched stays as it is (its stored reference still
  // sends). Stable callbacks in the deps: the context VALUE is rebuilt every
  // render, and re-running on each would start duplicate fetches.
  const getDraftAttachments = conversationsCtx?.getDraftAttachments
  const setDraftAttachments = conversationsCtx?.setDraftAttachments
  // By which chips lack theirs: one can get its stored copy long after the chat
  // was opened, when its session takes over what was written before.
  const unfetched = getDraftAttachments?.(conversation.id)
    ?.filter(needsHydration)
    .map((a) => a.id)
    .join(' ')
  // A draft from another browser brings its files while the chat is open, too.
  useEffect(() => {
    if (backend.id !== 'real' || !getDraftAttachments || !setDraftAttachments)
      return
    const conversationId = conversation.id
    const chips = getDraftAttachments(conversationId)
    if (!unfetched || !chips) return
    let cancelled = false
    void hydrateDraftAttachments(conversationId, chips).then((patches) => {
      if (cancelled || patches.size === 0) return
      // Re-read: the user may have attached or removed chips meanwhile.
      const live = getDraftAttachments(conversationId) ?? []
      setDraftAttachments(
        conversationId,
        live.map((a) => {
          const patch = patches.get(a.id)
          return patch && !a.file ? { ...a, ...patch } : a
        }),
        { reason: 'hydrate' },
      )
    })
    return () => {
      // Whoever comes next starts again: this one's bytes go nowhere.
      cancelled = true
    }
  }, [
    backend.id,
    conversation.id,
    unfetched,
    getDraftAttachments,
    setDraftAttachments,
  ])

  const importStatusPendingRef = useRef(false)
  // The side chat quote riding on the submit in flight. It is reported sent
  // the moment the message goes out (appended or queued), not when the turn
  // it starts ends; a send that stops short keeps the quote in its chip and
  // gives the composer back only the question.
  const sendingQuoteRef = useRef<{ prefix: string; sent: () => void } | null>(
    null,
  )
  const markQuoteSent = useCallback(() => {
    const quote = sendingQuoteRef.current
    sendingQuoteRef.current = null
    quote?.sent()
  }, [])
  const inSideChat = side !== undefined
  // A message as it was typed, without the side chat's quote.
  const asTyped = useCallback((payload: ComposerSubmitPayload) => {
    const prefix = sendingQuoteRef.current?.prefix
    const lead = prefix && payload.text.startsWith(prefix) ? prefix.length : 0
    return {
      text: payload.text.slice(lead),
      attachments: shiftOffsets(payload.attachments, -lead),
    }
  }, [])
  const putDraftBack = useCallback(
    (payload: ComposerSubmitPayload, unsure = false) => {
      if (!conversationsCtx) return
      // A send the composer still has to make clears the draft: that comes
      // first, or it would clear this one.
      flushSync(() => {})
      conversationsCtx.endFirstSend?.(conversation.id)
      // Added to what is there: the composer may hold newer text, and a
      // message the side panel sends never was its draft.
      const copy = { id: 'not-sent', ...asTyped(payload) }
      putBack(conversation.id, [copy])
      // At once: a key pressed before the composer is replaced would save
      // the old one's text over what was just put back.
      flushSync(() => refillComposers(conversation.id))
      // The person is in another chat by now, and this one says nothing.
      if (
        !inSideChat &&
        !hasOpenComposer(conversation.id) &&
        conversationsCtx.hasConversation(conversation.id)
      )
        noticeBackgroundStart({
          chatId: conversation.id,
          title: copy.text,
          reason: unsure
            ? 'the message is back in its composer. Look before you send it again'
            : 'the message is back in its composer',
          ...(unsure ? { unsure } : {}),
        })
      return copy
    },
    [conversationsCtx, putBack, asTyped, conversation.id, inSideChat],
  )
  const freshSession = useFreshSession(conversation.id)
  const armThisChat = useCallback(() => {
    armFreshSession(conversation.id)
    announce('Your next message starts a fresh session.')
  }, [conversation.id, announce])
  const keepThisSession = () => {
    armFreshSession(conversation.id, false)
    announcer.announce('Your next message goes on in the current session.')
    // The button goes away with the focus on it. A side chat's composer is
    // not on the bus.
    if (!side) requestComposerFocus(composerId)
    else {
      viewRef.current
        ?.querySelector<HTMLElement>('[contenteditable="true"]')
        ?.focus()
    }
  }
  // A side chat runs on its conversation's harness, whose controls it hides.
  const clearCatalog = useHarnessCatalog(
    chatCaps.harnesses && conversationsCtx !== null,
  )
  const clearHarness = harnessEntry(
    clearCatalog,
    side ? (conversation.harness ?? DEFAULT_HARNESS_ID) : harnessId,
  )
  const cannotClear = clearHarness.capabilities.clear
    ? null
    : clearHarness.id === DEFAULT_HARNESS_ID
      ? 'Needs a newer harness worker.'
      : `${clearHarness.name} can't start a fresh session in this chat.`
  const cannotClearRef = useRef(cannotClear)
  cannotClearRef.current = cannotClear
  // Whether this view is still there when something it started answers.
  const onScreenRef = useRef(false)
  useEffect(() => {
    onScreenRef.current = true
    return () => {
      onScreenRef.current = false
    }
  }, [])
  const usageLimits = useUsageLimits(
    runsOn === DEFAULT_HARNESS_ID ? chatProvider : runsOn,
    backend.id === 'real' && !readOnly,
  )
  const chatCommands = useChatCommands({
    conversationId: conversation.id,
    harness: harnessUi ? harnessId : undefined,
    enabled: backend.id === 'real' && !readOnly,
    loading: !chatCaps.loaded,
    inSideChat: Boolean(side),
    sideChats: chatCaps.sideChats,
    hasReply: conversation.messages.some((m) => m.role === 'assistant'),
    modelFixed: side
      ? "A side chat keeps its conversation's model."
      : !harnessControls.model
        ? `${harness.name} chooses its model itself.`
        : modelLocked
          ? "This chat's agent sets its model."
          : streamingIndicator
            ? 'The model can be changed once this reply has ended.'
            : modelSwitch.pending || harnessSwitch.pending
              ? 'This chat is changing its model or harness right now.'
              : null,
    modelIsTheAgents: !side && !harnessControls.model,
    openModelPicker: handleOpenModelPicker,
    openUsageLimits: usageLimits.open,
    usageLimitsPending: usageLimits.pending,
    clearFixed:
      cannotClear ??
      (conversation.parentId && !side
        ? 'This chat belongs to a sub-agent. Clear the chat that started it.'
        : saidSinceFresh(conversation.messages)
          ? null
          : 'This session is fresh already.'),
    armFreshSession: armThisChat,
    goalFixed:
      clearHarness.id !== DEFAULT_HARNESS_ID
        ? undefined
        : side
          ? "A side chat can't have a goal. Set it in the main chat."
          : conversation.parentId
            ? 'This chat belongs to a sub-agent. Set the goal in the chat that started it.'
            : !clearHarness.capabilities.goal
              ? 'Needs a newer harness worker.'
              : // A goal that is there can still be paused and cleared.
                goal
                ? null
                : newGoalFixed,
    newGoalFixed,
    describeGoal: () => describeGoal(goal, streamingIndicator, Date.now()),
    changeGoal: changeThisGoal,
    showSideChat: (id) => {
      if (onScreenRef.current) openSideChat(id)
      return onScreenRef.current
    },
    addToDraft: (id, typed) => {
      putBack(id, [{ id: 'side-chat', ...typed }])
      return conversationsCtx?.getDraftText(id)
    },
    giveBack: async (typed) => {
      await composerCleared()
      putDraftBack(typed)
    },
    stopCount: () => stops.get(conversation.id) ?? 0,
    warn: (text) =>
      onAppendMessage(conversation.id, makeSystemNotice(text, 'warn')),
    say: (text) => onAppendMessage(conversation.id, makeSystemNotice(text)),
  })
  const slashCommands = useMemo(
    () =>
      forksHere && started
        ? [...chatCommands.commands, FORK_ENTRY]
        : chatCommands.commands,
    [forksHere, started, chatCommands.commands],
  )
  // Taken by submitUnderWay once sendInOrder has assigned the session.
  const handedOverRef = useRef<(() => void) | null>(null)
  // The earlier message already claimed its session in sendInOrder. Arm the
  // next one now, before more typing replaces a held /clear in the editor.
  const whilePreparing = useStableCallback((text: string) => {
    if (
      messageRef.current?.trim() === text ||
      isStopGoingOut(conversation.id) ||
      messageWouldAnswer(conversation.id)
    )
      return
    // Keeping this in the pending slot would start a second copy after the first.
    if (
      forksHere &&
      parseForkCommand(text) &&
      forkCommandPending(conversation.id)
    ) {
      forkFailedRef.current(FORK_BUSY)
      return 'refused' as const
    }
    // A command still being looked up may turn out to be an ordinary message.
    if (handedOverRef.current || !isClearCommand(text)) return
    const clear = chatCommands.commands.find(
      (entry) => entry.command === CLEAR_COMMAND,
    )
    if (!clear?.run || clear.disabled || clear.yields) return
    clear.run()
    return 'consumed' as const
  })
  const runChatCommandRef = useRef(chatCommands.run)
  runChatCommandRef.current = chatCommands.run
  // The page goes away while a message still waits: it is in no draft then.
  // A new chat's draft is this browser's; another chat takes its text back
  // below.
  const keepText = useCallback(
    (payload: ComposerSubmitPayload) => {
      const prefix = sendingQuoteRef.current?.prefix
      keepWaitingText(conversation.id, {
        text:
          prefix && payload.text.startsWith(prefix)
            ? payload.text.slice(prefix.length)
            : payload.text,
        files: payload.attachments.length > 0,
      })
    },
    [conversation.id],
  )
  const lookedForText = useRef<string | null>(null)
  useEffect(() => {
    if (!conversationsCtx || conversation.draft) return
    if (lookedForText.current === conversation.id) return
    lookedForText.current = conversation.id
    const back = takeWaitingText(
      conversation.id,
      conversationsCtx.getDraftText(conversation.id),
    )
    if (!back) return
    // Not in the effect itself: the composer is replaced at once.
    queueMicrotask(() => {
      if (back.text) putDraftBack({ text: back.text, attachments: [] })
      if (back.files)
        onAppendMessage(
          conversation.id,
          makeSystemNotice(
            'the page was reloaded before your message went out. Add its files again.',
            'warn',
          ),
        )
    })
  }, [
    conversationsCtx,
    conversation.id,
    conversation.draft,
    putDraftBack,
    onAppendMessage,
  ])
  // A `/fork` this page was reloaded under is asked for again, which answers
  // the copy that was made meanwhile; without one its words are back here.
  const finishLeftForkRef = useRef(async () => {})
  finishLeftForkRef.current = async () => {
    const left = takeLeftFork(conversation.id)
    if (!left) return
    const { words, reply, askAgain } = left
    if (askAgain && forksHere && (await forkFromHere(words, reply))) return
    putDraftBack({ text: `/fork ${words}`, attachments: [] })
  }
  const draftKnown = conversation.hydrated !== false
  // biome-ignore lint/correctness/useExhaustiveDependencies: another chat starts over
  useEffect(() => {
    if (!draftKnown) return
    // Never in the effect itself: the composer is replaced at once. And no
    // longer than this for a list of agents that can't be read.
    const wait = forksKnown ? 0 : 5_000
    const timer = setTimeout(() => void finishLeftForkRef.current(), wait)
    return () => clearTimeout(timer)
  }, [conversation.id, draftKnown, forksKnown])
  const takeBack = useCallback(
    (message: HeldBack) => {
      // It is here now, which says more than the notice.
      dismissBackgroundNotice(conversation.id)
      // The session may have had the words in its draft already.
      const known = conversationsCtx?.getDraftText(conversation.id)?.trim()
      const text = message.text.trim()
      const there = known === text || known?.startsWith(`${text}\n\n`)
      putDraftBack(there ? { ...message, text: '' } : message)
      if (message.unsure)
        onAppendMessage(
          conversation.id,
          makeSystemNotice(
            'the page was reloaded while this message went out. It may have arrived: look before you send it again.',
            'warn',
          ),
        )
    },
    [putDraftBack, onAppendMessage, conversationsCtx, conversation.id],
  )
  useHeldMessage(readOnly || side ? null : conversation.id, {
    hasMessage: backend.hasMessage,
    onBack: takeBack,
  })
  /** Added at its end, in every open view of the chat. */
  const addToMessage = useCallback(
    (addition: MessageAddition) => {
      if (!conversationsCtx) return
      const id = conversation.id
      const { getDraftText, getDraftAttachments } = conversationsCtx
      const before = getDraftText(id) ?? ''
      const text = addition.text ? messageWith(before, addition) : before
      if (text !== before) conversationsCtx.setDraftText(id, text)
      if (addition.attachments.length > 0) {
        conversationsCtx.setDraftAttachments(id, [
          ...(getDraftAttachments(id) ?? []),
          ...addition.attachments,
        ])
      }
      refillComposers(id)
    },
    [conversationsCtx, conversation.id],
  )
  // An engine side chat sends no model or option: the harness runs it on
  // its lock (chat-projects §2.2), and refuses a different value.
  const sideLocked = Boolean(side?.locked)
  const sideLockedModel = side?.locked?.model ?? null
  const isNewChat = conversation.draft === true
  const beginFirstSend = conversationsCtx?.beginFirstSend
  const archive = conversationsCtx?.archivedConversations
  /**
   * `sent.settled`: the message is with the harness, or back in the draft.
   * `sent.later`: the stream is over, and that is still to come.
   */
  const submitUnderWay = useCallback(
    async (
      submitted: ComposerSubmitPayload,
      order: SendInOrder,
      requeued: { clearBehind?: string } | undefined,
      sent: { settled: () => void; later: Promise<unknown> | null },
      messageId: string,
      kept: Kept,
      isBack: () => void,
    ) => {
      const restoreDraft = (back: ComposerSubmitPayload, unsure = false) => {
        const copy = putDraftBack(back, unsure)
        isBack()
        return copy
      }
      const handedOver = handedOverRef.current ?? (() => {})
      handedOverRef.current = null
      onUsed?.()
      // What the composer shows as the person sends: read before any wait.
      const { offered, keep } = compactionRef.current
      const compactFirst = compactsBeforeSend(submitted.text, offered, keep)
      const conversationId = conversation.id
      let payload = submitted
      // Before anything waits: the composer empties itself next, which is not
      // the person throwing the unsent chat and its files away.
      if (conversation.draft) beginFirstSend?.(conversationId)
      if (submitBlockedRef.current || isStopGoingOut(conversation.id)) {
        await composerCleared()
        restoreDraft(payload)
        onAppendMessage(
          conversation.id,
          makeSystemNotice(
            'the chat could not send just then. Your message is back in the composer.',
            'warn',
          ),
        )
        return
      }
      if (messageWouldAnswer(conversationId)) {
        await composerCleared()
        restoreDraft(payload)
        showOpenQuestion(conversationId)
        return
      }
      // Sent again from here, what went wrong before is over.
      dismissBackgroundNotice(conversationId)
      // Also right after it got its session: the bytes are the browser's until
      // the session has them.
      if (payload.attachments.some(isNameOnly)) {
        const read = await withBytes(conversationId, payload.attachments)
        if (read.lost.length > 0) {
          restoreDraft(payload)
          onAppendMessage(
            conversationId,
            makeSystemNotice(
              `${read.lost.join(', ')} could not be read back, so nothing was sent. Remove it and attach it again.`,
              'warn',
            ),
          )
          return
        }
        payload = { ...payload, attachments: read.attachments }
      }
      // A message never runs in a mode other than the one just picked.
      const harnessBefore = harnessSendRef.current.harness
      const stopsBefore = stops.get(conversationId) ?? 0
      // Stop gives back what waits, as it does with the queue.
      const stopped = () => {
        if ((stops.get(conversationId) ?? 0) === stopsBefore) return false
        restoreDraft(payload)
        onAppendMessage(conversationId, makeSystemNotice(pulledBackNotice(1)))
        return true
      }
      // The rest of a send has the model of the harness it started in.
      const movedOn = () => {
        if (harnessSendRef.current.harness === harnessBefore) return false
        restoreDraft(payload)
        onAppendMessage(
          conversationId,
          makeSystemNotice(
            'the chat moved to another harness, so nothing was sent.',
            'warn',
          ),
        )
        return true
      }
      // `harness::send` carries `idempotency_key: messageId`, so the harness
      // appends the user message with the deterministic entry id
      // `e_idem_<messageId>`; using the same id here lets the
      // session::on-message-added snapshot reconcile this optimistic row in place.
      const rowId = predictedUserEntryId(messageId)
      const sentAt = Date.now()

      // Before the session exists: a failure keeps the draft, and nothing
      // runs in the person's own checkout instead. As the chat is now: another
      // send may have started it since this one began.
      const unsent =
        conversationNowRef.current.draft === true && !sessionBegunRef.current
      const starts = !readOnly && backend.id === 'real' && unsent
      const begun = starts ? beginChatStart(conversationId) : null
      if (starts && !begun) {
        // Its first message is on the way already.
        await composerCleared()
        restoreDraft(payload)
        onAppendMessage(
          conversationId,
          makeSystemNotice(
            'the chat is still starting. Your message is back in the composer.',
            'warn',
          ),
        )
        return
      }
      const orStopped = <T,>(work: Promise<T>): Promise<T | 'stopped'> =>
        begun ? Promise.race([work, begun.stopped]) : work
      // A new chat's message is held, with its files.
      // Another one's is in the outbox, or, where that keeps nothing, its text here.
      const keptOrStopped = (work: Promise<void>) =>
        begun || kept.open
          ? orStopped(work)
          : keptOverReload(work, () => keepText(payload))
      let workingDirForSend = workingDirRef.current
      let start: ChatStart | null = null
      let goesOn = false
      let turnEstablished = false
      let model: ModelId | null = null
      /** The model's options as this message takes them along. */
      let turnOptions: ProviderOptionSelection[] | undefined
      // The first message stays held until the harness has it: a reload while
      // its files upload finds it again. A side chat's own quote rides on it,
      // so that one is held only until its session exists.
      const held = begun !== null && !inSideChat
      const arrived = () => {
        if (held) releaseMessage(conversationId)
      }
      const giveBack = () => {
        if (begun)
          returnMessage(conversationId, {
            text: conversationsCtx?.getDraftText(conversationId),
            attachments: conversationsCtx?.getDraftAttachments(conversationId),
          })
      }
      try {
        if (begun) {
          // The bubble forms out of the composer: its row stands there from now on.
          bindComposerHandoff(rowId)
          holdMessage(
            conversationNowRef.current,
            payload.text,
            payload.attachments,
            {
              id: rowId,
              createdAt: sentAt,
              ...(harnessSendRef.current.compact &&
              parseCompactCommand(payload.text.trim()) !== null
                ? { command: true }
                : {}),
            },
          )
        }
        const optionsChange = optionChanges(conversationId, harnessBefore)
        // As they are now: what is changed while this waits is for the next one.
        const now = sideLocked ? undefined : sendModelOptions()
        // `/compact` has no use for them, in iii or as an agent's own command,
        // so it doesn't wait: a harness keeps the last ones when a send names
        // none.
        const chosen =
          now instanceof Promise &&
          parseCompactCommand(payload.text.trim()) !== null
            ? undefined
            : now
        if (now instanceof Promise) now.catch(() => {})
        const reads = chosen instanceof Promise
        if (!(chosen instanceof Promise)) turnOptions = chosen
        const notTaken = (why: string, err: unknown) => {
          restoreDraft(payload)
          onAppendMessage(
            conversationId,
            makeSystemNotice(
              `${why}, so nothing was sent — ${errText(err)}`,
              'error',
            ),
          )
        }
        if (optionsChange) {
          try {
            // Stopped without a Stop here: the chat was deleted.
            if ((await keptOrStopped(optionsChange)) === 'stopped')
              return void stopped()
          } catch (err) {
            return notTaken("the agent's option was not changed", err)
          }
        }
        if (chosen instanceof Promise) {
          const read = chosen.then((options) => {
            turnOptions = options
          })
          try {
            if ((await keptOrStopped(read)) === 'stopped') return void stopped()
          } catch (err) {
            return notTaken("the model's options could not be read", err)
          }
        }
        // Nor in one that is not read yet, or still on its way to the gate.
        // Asked only now: another one may have been picked during the wait
        // before.
        const modeHolds = modeSettled()
        if (modeHolds) {
          try {
            if ((await keptOrStopped(modeHolds)) === 'stopped')
              return void stopped()
          } catch (err) {
            restoreDraft(payload)
            onAppendMessage(
              conversationId,
              makeSystemNotice(
                `this chat's permission mode could not be read or set, so nothing was sent — ${errText(err)}`,
                'error',
              ),
            )
            return
          }
        }
        // No row shows a turn, yet iii's harness can hold one: the first was
        // stopped before its first word, or the person went back to before it.
        // It would refuse the agent, now and with every later message. While the
        // chat works, the message is queued and carries none.
        const asksForTurn =
          backend.id === 'real' &&
          harnessId === DEFAULT_HARNESS_ID &&
          !isStreaming &&
          !serverWorking &&
          !imported &&
          !unsent &&
          !turnEstablishedFrom(messagesRef.current)
        let holdsTurn = false
        if (asksForTurn) {
          const asked = harnessHoldsTurn(conversationId).then((held) => {
            holdsTurn = held
          })
          if ((await keptOrStopped(asked)) === 'stopped') return void stopped()
        }
        if (
          (optionsChange || reads || modeHolds || asksForTurn) &&
          (stopped() || movedOn())
        )
          return
        // Only the session's first send carries the prompt selection and the
        // agent; the harness inherits them afterwards and refuses a repeated
        // options.agent (see selectionForSend / agentIdForSend). Gate on a row
        // a turn produced rather than a user row: if an earlier send failed
        // before a turn ran, there is nothing to inherit yet and the retry
        // must carry the prompt again. Function-call rows count as well as
        // assistant text: a turn ran, and a first turn that ends on
        // harness::ask produces only calls (see turnEstablishedFrom).
        turnEstablished = holdsTurn || turnEstablishedFrom(messagesRef.current)
        if (imported) {
          const preparing = !isStreaming && !serverWorking
          if (preparing && importStatusPendingRef.current) {
            await composerCleared()
            restoreDraft(payload)
            return
          }
          if (preparing) {
            importStatusPendingRef.current = true
            setImportedTurnEstablished(null)
          }
          try {
            turnEstablished = Boolean(
              (await getTurnStatus(await getIiiClient(), conversationId))
                ?.turn_id,
            )
            setImportedTurnEstablished(turnEstablished)
            setImportTurnError(null)
          } catch (error) {
            setImportTurnError(errText(error))
            restoreDraft(payload)
            return
          } finally {
            if (preparing) importStatusPendingRef.current = false
          }
          if (
            !turnEstablished &&
            (!conversation.model || !conversation.workingDir)
          ) {
            restoreDraft(payload)
            return
          }
        }

        // Steering a discovered/sub-agent session: inherit the model the
        // transcript shows when the conversation carries none of its own. The
        // catalog-resolved id goes first: a profile's plain router id
        // (`claude-code/claude-haiku-5-5`) would otherwise reach the backend
        // without its provider, which then guesses one from the name.
        model = effectiveModel ?? conversation.model ?? sideLockedModel
        if (!model) {
          await composerCleared()
          restoreDraft(payload)
          onAppendMessage(
            conversationId,
            makeSystemNotice('select a model before sending.', 'warn'),
          )
          return
        }

        // The folder picked for a new chat is gone, or not ours to open: its
        // first message does not run in another one behind the person's back.
        const picked =
          workingDirEnabled &&
          unsent &&
          (!conversationNowRef.current.workingDirPrefilled ||
            conversationNowRef.current.workingDirAwaits !== undefined)
        while (picked && workingDirForSend) {
          const check = await orStopped(validateWorkspaceDir(workingDirForSend))
          if (check === 'stopped') return void stopped()
          // One picked while this one was looked at is the one that counts.
          if (workingDirRef.current !== workingDirForSend) {
            workingDirForSend = workingDirRef.current
            continue
          }
          if (check.ok || !isInvalidWorkspace(check)) break
          restoreDraft(payload)
          onAppendMessage(
            conversationId,
            makeSystemNotice(
              `the folder of this chat can't be opened (${workingDirForSend}). Pick a folder in the composer and send again.`,
              'warn',
            ),
          )
          return
        }
        if (begun) {
          // As it is now: another folder may have been picked during the check,
          // and its project with it.
          const { projectId, keepFolder, ownWorktree, noProject } =
            conversationNowRef.current
          try {
            const made = await orStopped(
              startNewChat({
                id: conversationId,
                draft: true,
                parentId: conversation.parentId,
                projectId,
                workingDir: workingDirForSend,
                keepFolder,
                ownWorktree,
                noProject,
              }),
            )
            if (made === 'stopped') return void stopped()
            start = made
          } catch (err) {
            restoreDraft(payload)
            onAppendMessage(
              conversationId,
              makeSystemNotice(
                `could not start this chat, so nothing was sent: ${errText(err)}`,
                'error',
              ),
            )
            return
          }
          if (stopped()) return
        }

        // Materialise draft conversations in session-manager before the first
        // write (no-op for existing sessions and mock backends).
        if (backend.id === 'real' && ensureSession) {
          try {
            await ensureSession(
              conversationId,
              payload.text,
              start?.folder
                ? {
                    workingDir: start.folder,
                    ...(start.worktree ? { keepFolder: true } : {}),
                    ...(start.projectId ? { projectId: start.projectId } : {}),
                  }
                : undefined,
            )
            kept.hasSession()
            if (unsentInNoProject) {
              await assignProject([conversationId], NO_PROJECT)
            }
          } catch (err) {
            // Nothing was sent: the text goes back into the composer (and into
            // the new chat's saved draft) rather than being lost with the error.
            restoreDraft(payload)
            onAppendMessage(
              conversationId,
              makeSystemNotice(
                `could not create the session — ${errText(err)}`,
                'error',
              ),
            )
            return
          }
        }
        if (begun) {
          chatStarted(conversationId)
          sessionBegunRef.current = true
          if (start?.folder) workingDirRef.current = start.folder
          if (start?.notice)
            onAppendMessage(conversationId, makeSystemNotice(start.notice))
          holdOn(conversationId)
          // Stop came while the session was being created.
          if (stopped() || movedOn()) return
        }
        goesOn = true
      } finally {
        if (begun) {
          if (!goesOn) giveBack()
          else if (!held) releaseMessage(conversationId)
          begun.end()
        }
      }

      const worktree = start?.worktree
      if (start?.folder) workingDirForSend = start.folder
      if (worktree) {
        // Just made, so nothing to check; and the check answers with the
        // folder of the last render, which is the person's own checkout.
        void syncEditorWorkspace(worktree.folder)
      } else if (workingDirForSend) {
        const reconciled = await folderForSend(workingDirForSend)
        if (reconciled === undefined) {
          // The folder is gone: nothing is sent, the text goes back into the
          // composer, and the notice above it asks where the chat goes on.
          restoreDraft(payload)
          giveBack()
          onAppendMessage(
            conversationId,
            makeSystemNotice(
              `nothing was sent: this chat's folder isn't there any more (${workingDirForSend}). Your message is back in the composer.`,
              'warn',
            ),
          )
          return
        }
        workingDirForSend = reconciled
      }

      // Writing in an archived chat takes it out of the archive: from then on
      // it is a chat like any other. The message waits for nothing, and when
      // that fails the list says where the chat still is.
      if (archive?.chats.some((chat) => chat.id === conversationId))
        void archive.set(conversationId, false).then((result) => {
          if (result?.error !== undefined)
            tellListFailure(
              `The chat you wrote in is still archived: ${errText(result.error)}`,
            )
        })

      const trimmed = payload.text.trim()
      // `/compact` starts no turn (the harness runs it as a compaction), so
      // the row is flagged `command` and never marks the session working.
      // Text after the command is one-shot guidance for the summariser.
      // `/compact` is a command only in iii; another harness that takes it
      // gets it as its turn's message, like any prompt (H21).
      const compact = harnessSendRef.current.compact
        ? parseCompactCommand(trimmed)
        : null
      const isCompact = compact !== null
      if (isCompact && payload.attachments.length > 0) {
        await composerCleared()
        restoreDraft(payload)
        onAppendMessage(
          conversationId,
          makeSystemNotice(
            '/compact takes no files. Remove them, or write a message to send with them.',
            'warn',
          ),
        )
        return
      }
      // `/clear` goes out right before the message, so one that was turned
      // away until here leaves the chat waiting for the next.
      if (order.startsFresh) {
        await composerCleared()
        if (cannotClearRef.current) {
          // The chat moved to a harness that can't since.
          restoreDraft(payload)
          onAppendMessage(
            conversationId,
            makeSystemNotice(
              `Nothing was sent, because it was to start a fresh session. ${cannotClearRef.current} Send it again to go on in this one.`,
              'warn',
            ),
          )
          // Used up: the next message is not to start one.
          await order.start(async () => {})
          return
        }
        // Until then a reload would lose it.
        const answeredFor = conversationsCtx?.keepUntilSent(
          conversationId,
          asTyped(payload),
        )
        try {
          await order.start(async () => {
            if ((stops.get(conversationId) ?? 0) !== stopsBefore) {
              // Stopped while it waited for the messages before it.
              return false
            }
            // Nothing to put away: the session is fresh as it is.
            if (
              conversation.hydrated &&
              !saidSinceFresh(messagesRef.current) &&
              queuedStripRef.current.length === 0
            ) {
              return
            }
            const key = `${messageId}_clear`
            const id = predictedUserEntryId(key)
            // A Stop meanwhile names it, and the harness holds it.
            const answered = beginSend(conversationId, id)
            const queued = await backend
              .clearSession?.(sessionId, key)
              .finally(answered)
            if (!queued) return
            if (
              stopAndHold ||
              (stops.get(conversationId) ?? 0) === stopsBefore
            ) {
              setServerQueued((rows) => [
                ...rows.filter((row) => row.id !== id),
                {
                  id,
                  text: CLEAR_COMMAND,
                  queuedAt: Date.now(),
                  canHold: true,
                },
              ])
              return
            }
            // A Stop came before the row was there for it to take back.
            const removed = await backend
              .removeQueued?.(conversationId, id)
              .catch(() => true)
            return !removed
          })
          if (stopped()) return
        } catch (err) {
          restoreDraft(payload)
          onAppendMessage(
            conversationId,
            makeSystemNotice(
              `Nothing was sent, because no fresh session could start. ${errText(err)}`,
              'warn',
            ),
          )
          return
        } finally {
          answeredFor?.()
        }
      }
      const userMsg: UserMessage = {
        id: rowId,
        role: 'user',
        content: payload.text,
        attachments:
          payload.attachments.length > 0 ? payload.attachments : undefined,
        createdAt: sentAt,
        ...(payload.skills ? { skills: payload.skills } : {}),
        ...(isCompact ? { command: true } : {}),
      }
      if (held) holdSent(conversationId, userMsg.id)

      // Mid-stream sends are queued by the harness (MOT-3837): the message
      // waits above the composer instead of rendering mid-transcript, and pops
      // into the chat when its drained row arrives via session events.
      // `/compact` waits with them, and what is sent after it waits for it.
      const willQueue =
        // Another agent compacts in a turn of its own: the message waits
        // behind it, and a Stop gives it back like any that waits.
        (isStreaming ||
          serverWorking ||
          (compactFirst && !harnessSendRef.current.compact)) &&
        Boolean(backend.queueMessage)

      // The send failed. Puts the message back in the composer and says why
      // (`notice`), unless the harness has it after all (`false`): offered
      // again, it would go out twice. One a Stop took back meanwhile is
      // there already.
      const notSent = async (notice: string) => {
        const has = await backend.hasMessage?.(sessionId, userMsg.id)
        if (has) {
          arrived()
          return false
        }
        if (backInComposer.has(userMsg.id)) {
          giveBack()
          isBack()
          return true
        }
        const unsure = Boolean(backend.hasMessage) && has === undefined
        conversationsCtx?.settleUnsentMessage(conversationId, userMsg.id, {
          keepRow: unsure,
        })
        const copy = restoreDraft(payload, unsure)
        giveBack()
        if (unsure && copy) {
          rememberUnsure({ ...copy, id: userMsg.id })
        } else {
          backInComposer.add(userMsg.id)
        }
        const content = unsure
          ? `${notice}. It may have arrived: look before you send it again.`
          : notice
        onAppendMessage(conversationId, makeSystemNotice(content, 'error'))
        announcer.announceAssertive(content)
        return true
      }

      // Back in front of the `/clear` it stood before, once the harness has it.
      const keepPlace = async () => {
        const clear = requeued?.clearBehind
        if (!clear) return
        const moved = await backend
          .moveQueued?.(conversationId, userMsg.id, clear)
          .catch(() => false)
        // One the person removed meanwhile started nothing.
        if (moved || (await backend.hasMessage?.(sessionId, clear)) === false) {
          return
        }
        onAppendMessage(
          conversationId,
          makeSystemNotice(
            'that message is behind /clear now, so the fresh session gets it',
            'warn',
          ),
        )
      }

      // An agent selection resolves server-side (options.agent) and supplies
      // prompt + skills itself; suppressing the client-side selection also
      // covers pre-upgrade drafts whose persisted namedBody would otherwise
      // collide with the agent field.
      const agentId = conversation.agentProfile
        ? turnEstablished || willQueue
          ? undefined
          : conversation.agentProfile.id
        : agentIdForSend(effectiveSystemPrompt, {
            turnEstablished,
            willQueue,
          })
      const systemPrompt = agentId
        ? null
        : selectionForSend(effectiveSystemPrompt, turnEstablished)
      const skills = agentId
        ? undefined
        : skillSelectionForSend(conversation.skills, {
            turnEstablished,
            willQueue,
          })

      // "Keep" is for the one message that goes out with it.
      const spendKeep = () => {
        if (keep) setKeepsHistory(conversationId, false)
      }

      // Behind a compaction nothing runs yet that would say the chat is busy:
      // the message waits in the strip while its files upload.
      const showWaiting = (draft = userMsg) => {
        if (!awayRef.current) {
          setQueuedDrafts((drafts) => [
            ...drafts.filter((d) => d.id !== userMsg.id),
            draft,
          ])
        }
        setPendingQueueIds((ids) => new Set(ids).add(userMsg.id))
      }
      const stopWaiting = () => {
        preparingSends.delete(userMsg.id)
        setQueuedDrafts((drafts) => drafts.filter((d) => d.id !== userMsg.id))
        setPendingQueueIds((ids) => {
          if (!ids.has(userMsg.id)) return ids
          const next = new Set(ids)
          next.delete(userMsg.id)
          return next
        })
      }
      if (willQueue && compactFirst) {
        preparingSends.add(userMsg.id)
        showWaiting()
      }
      if (!willQueue) {
        setSentHere((count) => count + 1)
        followEndRef.current?.()
        bindComposerHandoff(userMsg.id)
        onAppendMessage(conversationId, userMsg)
        markQuoteSent()
      }

      // Mid-stream send (MOT-3837): a turn is already streaming, so the
      // harness queues the message and delivers it when the stream ends. No
      // second stream loop — the live one keeps rendering. The draft chip
      // above the composer stands in until the drained row (same predicted
      // entry id) arrives via session events and pops it into the chat.
      const queueDraft = async (
        draft: UserMessage,
        send: () => Promise<unknown>,
      ) => {
        showWaiting(draft)
        const answered = beginSend(conversationId, userMsg.id)
        // `/compact` leaves the choice to the message it was made for.
        const spent = () => {
          markQuoteSent()
          if (!isCompact) spendKeep()
        }
        try {
          const noted = kept.out()
          if (noted) {
            // A Stop leaves it to the look below: it is in no queue yet.
            preparingSends.add(userMsg.id)
            await noted
            preparingSends.delete(userMsg.id)
          }
          if (stopped()) {
            // An older harness's Stop would take it for delivered.
            backInComposer.add(userMsg.id)
            conversationsCtx?.settleUnsentMessage(conversationId, userMsg.id, {
              keepRow: false,
            })
            setQueuedDrafts((drafts) =>
              drafts.filter((d) => d.id !== userMsg.id),
            )
            giveBack()
            return
          }
          const queueing = send()
          // A Stop that finds nothing to take back yet waits for the answer.
          queueingSends.set(userMsg.id, queueing)
          handedOver()
          await queueing
          // A reload needs the first message until the harness has it.
          arrived()
          order.arrived()
          kept.done()
          spent()
          if (keep && !isCompact) keptInQueue.add(userMsg.id)
          await keepPlace()
        } catch (err) {
          if (await notSent(`could not queue the message — ${errText(err)}`)) {
            setQueuedDrafts((drafts) =>
              drafts.filter((d) => d.id !== userMsg.id),
            )
          } else {
            spent()
            // Only its answer was lost: nothing has gone wrong.
            if (!isConnectionLost(err)) {
              onAppendMessage(
                conversationId,
                makeSystemNotice(
                  `your message arrived, but the harness reported an error — ${errText(err)}`,
                  'warn',
                ),
              )
            }
            await keepPlace()
          }
        } finally {
          queueingSends.delete(userMsg.id)
          answered()
          setPendingQueueIds((ids) => {
            if (!ids.has(userMsg.id)) return ids
            const next = new Set(ids)
            next.delete(userMsg.id)
            return next
          })
        }
      }

      if (compact) {
        // A server-backed session sends the command through `harness::send`:
        // the harness keeps it as a `command` row under this row's entry id
        // (so this row and the harness's are one, live or re-read), and
        // every client watching the session sees the compaction start (a
        // notice, and "compacting context" on the status line) and end (the
        // marker, or a notice saying why not). One sent while another runs
        // gets a `busy` notice under this row's id instead. Nothing here
        // waits on the summariser.
        if (backend.sendCompactCommand) {
          const { sendCompactCommand } = backend
          const sendIt = () =>
            sendCompactCommand(
              sessionId,
              model,
              // The harness knows the command in lower case only.
              trimmed.replace(/^\S+/, COMPACT_COMMAND),
              messageId,
            )
          // It takes no files, here or in the queue.
          if (willQueue) {
            // Also a Stop pressed while this send was prepared.
            if (stopped()) {
              giveBack()
              return
            }
            await queueDraft({ ...userMsg, attachments: undefined }, sendIt)
            return
          }
          try {
            const noted = kept.out()
            if (noted) await noted
            const { queued } = await sendIt()
            arrived()
            kept.done()
            // The agent works after all: it stands in the queue, not in the chat.
            if (queued) {
              conversationsCtx?.settleUnsentMessage(
                conversationId,
                userMsg.id,
                { keepRow: false },
              )
            }
          } catch (err) {
            await notSent(`compact failed: ${errText(err)}`)
          }
          return
        }
        arrived()
        if (!backend.compactSession) {
          onAppendMessage(
            conversationId,
            makeSystemNotice(
              '/compact not supported by this backend.',
              'error',
            ),
          )
          return
        }
        const pendingId = uid()
        onAppendMessage(conversationId, {
          id: pendingId,
          role: 'system',
          content: 'compacting session',
          tone: 'info',
          createdAt: Date.now(),
        })
        setIsStreaming(true)
        handedOver()
        try {
          const result = await backend.compactSession(
            sessionId,
            model,
            contextWindow,
            compact.instructions,
          )
          if (result.status === 'ok') {
            const marker: SystemMessage = {
              id: uid(),
              role: 'system',
              kind: 'compaction',
              content: formatCompactResult(result),
              tone: 'info',
              summaryText: result.summaryText,
              tokensBefore: result.tokensBefore,
              createdAt: Date.now(),
            }
            onCompactConversation(conversationId, marker)
          } else {
            onPatchMessage(conversationId, pendingId, {
              content: formatCompactResult(result),
              tone: compactResultTone(result),
            })
          }
        } catch (err) {
          onPatchMessage(conversationId, pendingId, {
            content: `compact failed: ${errText(err)}`,
            tone: 'error',
          })
        } finally {
          setIsStreaming(false)
        }
        return
      }

      // Expand `#file(path:from-to)` line windows into attachment blocks
      // (real backend with a working dir only). A whole-file or folder
      // mention is a reference: the token stays in the text and the agent
      // reads it on demand. Failures never block the send — a failed window
      // becomes a placeholder block plus a warn notice.
      let attachedBlocks: string[] | undefined
      const workingDir = workingDirForSend
      const mentionPaths =
        backend.id === 'real' && workingDir
          ? parseFileMentions(payload.text)
          : []
      if (workingDir && mentionPaths.length > 0) {
        const expanded = await expandFileMentions(workingDir, mentionPaths)
        attachedBlocks = expanded.blocks
        if (expanded.attachments.length > 0 && !willQueue) {
          onPatchMessage(conversationId, userMsg.id, {
            attachments: [
              ...(userMsg.attachments ?? []),
              ...expanded.attachments.map((a) => ({
                id: `mention-${a.path}`,
                name: a.path,
                size: a.size,
                type: 'text/x-file-mention',
              })),
            ],
          })
        }
        for (const failure of expanded.failures) {
          onAppendMessage(
            conversationId,
            makeSystemNotice(
              `could not attach ${failure.path} — ${failure.reason}`,
              'warn',
            ),
          )
        }
      }

      // Attachments are not text. A PDF or an office document read as bytes
      // reaches the model as noise, and an image reaches it as nothing at all,
      // so each kind is expanded on this machine first: documents into
      // `<attached-file …>` markdown blocks, pictures into image content
      // blocks. Failures never block the send — an unreadable attachment
      // becomes a placeholder block plus a warn notice, so the model knows it
      // was handed something that could not be read.
      let attachedImages: HarnessImageBlock[] | undefined
      let attachedFiles: FileBlock[] | undefined
      let storedNow: UploadedAttachments['uploaded'] = []
      if (
        backend.id === 'real' &&
        hasStorableAttachments(payload.attachments)
      ) {
        // The originals are stored before anything is derived from them.
        // Every kind goes — the expansion below keeps only what a model can
        // read, and the file a person may want back is exactly the one it
        // could not. The `file` blocks this yields ADD to the expansions on
        // the message; the harness strips them before the model sees it. A
        // store failure is a notice, never a blocked send.
        // The bubble is already in the transcript; until the turn starts it
        // says what the send is doing — storing each file, then reading them
        // for the model — so a slow upload never reads as a dropped message.
        // A queued send has no bubble yet (its draft chip stands in).
        const unstored = (files: Attachment[]) =>
          files.filter((a) => a.file && !a.attachmentId).map((a) => a.id)
        const showUpload = (upload: MessagePatch['upload']) => {
          if (!willQueue) onPatchMessage(conversationId, userMsg.id, { upload })
        }
        let uploadSettled = false
        try {
          // One the draft was still storing goes out with that copy.
          const pendingIds = unstored(payload.attachments)
          if (pendingIds.length > 0) {
            showUpload({
              phase: 'uploading',
              done: 0,
              total: pendingIds.length,
              pendingIds,
            })
          }
          const attachments =
            (await conversationsCtx?.takeDraftUploads(payload.attachments)) ??
            payload.attachments
          const newIds = unstored(attachments)
          const total = pendingIds.length
          const taken = total - newIds.length
          const stored = await uploadAttachments(
            sessionId,
            attachments,
            undefined,
            ({ done }) =>
              showUpload({
                phase: 'uploading',
                done: taken + done,
                total,
                pendingIds: newIds.slice(done),
              }),
          )
          showUpload({ phase: 'reading', done: total, total })
          if (stored.blocks.length > 0) attachedFiles = stored.blocks
          storedNow = stored.uploaded
          for (const failure of stored.failures) {
            onAppendMessage(
              conversationId,
              makeSystemNotice(
                `could not store ${failure.name} — ${failure.reason}`,
                'warn',
              ),
            )
          }
          // The stored ids go onto the chips BEFORE the expansion so a picture's
          // inline image block names its original. That link is what lets a
          // later transcript read leave the bytes out and fetch them when the
          // chip scrolls into view, instead of pulling every past screenshot
          // on open.
          const expanded = await expandAttachments(
            linkStoredAttachments(attachments, stored.uploaded),
            {
              vision: visionRef.current.supports,
              model: visionRef.current.model,
            },
          )
          if (expanded.blocks.length > 0) {
            attachedBlocks = [...(attachedBlocks ?? []), ...expanded.blocks]
          }
          if (expanded.images.length > 0) attachedImages = expanded.images
          // Drop the source bytes and relabel the chip with what the expansion
          // made of each attachment. The relabel runs before the model is called,
          // so it never shows up as a function call — without it a person has no
          // way to tell the document was read at all.
          //
          // The `file` removal is NOT conditional on anything having been read:
          // an attachment that failed, or an image refused for a model that
          // cannot see, has finished its job too, and keeping its bytes would
          // hold the whole file in memory for as long as the conversation stays
          // open. Only the label depends on a matching entry.
          //
          // The stored id rides along on the same patch: it is what lets the
          // chip hand the original back out once the bytes are gone from here.
          if (!willQueue) {
            const byId = new Map(expanded.read.map((r) => [r.id, r.label]))
            const storedById = new Map(stored.uploaded.map((u) => [u.id, u]))
            onPatchMessage(conversationId, userMsg.id, {
              attachments: (userMsg.attachments ?? []).map(({ file, ...a }) => {
                void file
                const kept = storedById.get(a.id)
                return {
                  ...a,
                  name: byId.get(a.id) ?? kept?.name ?? a.name,
                  ...(kept ? { attachmentId: kept.attachmentId } : {}),
                }
              }),
              upload: undefined,
            })
            uploadSettled = true
          }
          for (const failure of expanded.failures) {
            onAppendMessage(
              conversationId,
              makeSystemNotice(
                `could not read ${failure.name} — ${failure.reason}`,
                'warn',
              ),
            )
          }
        } finally {
          if (!uploadSettled) showUpload(undefined)
        }
      }

      // Every `/skill:<id>` the palette offered expands here, wherever it
      // sits in the text: each resolved body rides as another attachment
      // block while the typed text (commands + prose) stays the user
      // message. Slash-prefixed prose never resolves (the expander is gated
      // on the palette's fetched entries).
      const slashExpansions =
        backend.id === 'real'
          ? await expandSlashInvocations(
              trimmed,
              // A fresh session has not read any yet, also while its
              // `/clear` still waits in the queue.
              order.startsFresh ||
                queuedStripRef.current.some((row) => isClearCommand(row.text))
                ? undefined
                : loadedSkillIds(messagesRef.current),
              payload.skills,
              chatSkillsRef.current,
            )
          : []
      const slashChips: Attachment[] = []
      for (const expansion of slashExpansions) {
        if (expansion.status === 'attached') {
          attachedBlocks = [...(attachedBlocks ?? []), expansion.block]
          slashChips.push(slashChip(expansion.inv, expansion.block.length))
        } else if (expansion.status === 'off') {
          onAppendMessage(
            conversationId,
            makeSystemNotice(
              `The skill ${expansion.name} is ${expansion.where}, so ${expansion.command} went out as plain words. To use it once, or to switch it on, type /${expansion.name} and pick it in the menu.`,
            ),
          )
        } else {
          onAppendMessage(
            conversationId,
            makeSystemNotice(
              `could not attach ${expansion.command} — sending the message as typed`,
              'warn',
            ),
          )
        }
      }
      // The bodies travel as blocks, never as visible text — show the same
      // chips the hydrated transcript will collapse the blocks into.
      if (slashChips.length > 0 && !willQueue) {
        onPatchMessage(conversationId, userMsg.id, {
          attachments: [...(userMsg.attachments ?? []), ...slashChips],
        })
      }

      if (willQueue && backend.queueMessage) {
        const { queueMessage } = backend
        // Also a Stop pressed while this send was prepared.
        if (stopped()) {
          stopWaiting()
          giveBack()
          return
        }
        // What the draft said of a file is over once the message has it.
        const queued = {
          ...userMsg,
          attachments: userMsg.attachments?.map((a) =>
            storedNow.some(({ id }) => id === a.id)
              ? { ...a, notInDraft: undefined }
              : a,
          ),
        }
        preparingSends.delete(userMsg.id)
        const afterTurn =
          canJoinRef.current && waitsForTurn(loadFollowUp(), payload.opposite)
        if (afterTurn) afterTurnRef.current.add(userMsg.id)
        await queueDraft(queued, () =>
          queueMessage(payload.text || ATTACHMENTS_ONLY, model, {
            sessionId,
            messageId,
            thinkingLevel: sendThinkingLevel,
            speed: sendSpeed,
            modelOptions: turnOptions,
            systemPrompt,
            skills,
            ...(agentId ? { agent: agentId } : {}),
            ...(harnessSendRef.current.harness
              ? { harness: harnessSendRef.current.harness }
              : {}),
            workingDir: workingDirForSend,
            approvalGateAvailable: approvalEnabled,
            ...(afterTurn ? { afterTurn: true } : {}),
            ...(sideLocked ? { sideChatLocked: true } : {}),
            ...(compactFirst ? { compactFirst: true } : {}),
            ...(attachedBlocks && attachedBlocks.length > 0
              ? { attachedBlocks }
              : {}),
            ...(attachedImages && attachedImages.length > 0
              ? { attachedImages }
              : {}),
            ...(attachedFiles && attachedFiles.length > 0
              ? { attachedFiles }
              : {}),
          }),
        )
        return
      }

      const controller = new AbortController()
      abortRef.current = controller
      setIsStreaming(true)
      handedOver()
      setDrainingQueue(false)
      stopSeenRef.current = false
      setTurnPhase('sending')

      let thoughtId: string | null = null
      let thoughtBuffer = ''
      let fcallId: string | null = null
      const fcallMap = new Map<string, string>()
      let assistantId: string | null = null
      let assistantBuffer = ''
      let streamEndedNormally = false
      let sendFailed = false
      let streamFailed = false
      let hasEnded: (error: Error | null) => void = () => {}
      const ended = new Promise<Error | null>((resolve) => {
        hasEnded = resolve
      })
      // Refused: the stream says it, or after a Stop only `ended` does.
      let back: Promise<boolean> | null = null
      const putBackOnce = (notice: string) => {
        back ??= notSent(notice)
        return back
      }

      try {
        const noted = kept.out()
        if (noted) await noted
        if (controller.signal.aborted) {
          conversationsCtx?.settleUnsentMessage(conversationId, userMsg.id, {
            keepRow: false,
          })
          restoreDraft(payload)
          onAppendMessage(conversationId, makeSystemNotice(pulledBackNotice(1)))
          // Nothing went out, so nothing answers.
          hasEnded(null)
          return
        }
        for await (const event of backend.stream(
          payload.text || ATTACHMENTS_ONLY,
          model,
          {
            signal: controller.signal,
            sessionId,
            messageId,
            thinkingLevel: sendThinkingLevel,
            speed: sendSpeed,
            modelOptions: turnOptions,
            systemPrompt,
            skills,
            ...(agentId ? { agent: agentId } : {}),
            ...(harnessSendRef.current.harness
              ? { harness: harnessSendRef.current.harness }
              : {}),
            workingDir: workingDirForSend,
            approvalGateAvailable: approvalEnabled,
            ...(sideLocked ? { sideChatLocked: true } : {}),
            approvalSessionMatcher,
            approvalEventsExternallyManaged: true,
            onSendEnded: (error) => {
              if (!error) {
                arrived()
                order.arrived()
                kept.done()
                spendKeep()
                sent.settled()
              }
              hasEnded(error)
            },
            ...(compactFirst ? { compactFirst: true } : {}),
            ...(attachedBlocks && attachedBlocks.length > 0
              ? { attachedBlocks }
              : {}),
            ...(attachedImages && attachedImages.length > 0
              ? { attachedImages }
              : {}),
            ...(attachedFiles && attachedFiles.length > 0
              ? { attachedFiles }
              : {}),
          },
        )) {
          switch (event.kind) {
            case 'thought-start': {
              const msg: ThoughtMessage = {
                id: uid(),
                role: 'thought',
                content: '',
                durationMs: 0,
                streaming: true,
                createdAt: Date.now(),
              }
              thoughtId = msg.id
              thoughtBuffer = ''
              onAppendMessage(conversationId, msg)
              break
            }
            case 'thought-token': {
              if (!thoughtId) break
              thoughtBuffer += event.token
              onPatchMessage(conversationId, thoughtId, {
                content: thoughtBuffer,
              })
              break
            }
            case 'thought-end': {
              if (!thoughtId) break
              onPatchMessage(conversationId, thoughtId, {
                streaming: false,
                durationMs: event.durationMs,
              })
              break
            }
            case 'fcall-start': {
              if (event.functionCallId) {
                // Dedupe against rows created earlier in this stream AND
                // rows the session-events reconciler derived from the
                // assistant entry's function_call blocks.
                const existing =
                  [...fcallMap.entries()].find(
                    ([, fcid]) => fcid === event.functionCallId,
                  )?.[0] ??
                  messagesRef.current.find(
                    (m) =>
                      m.role === 'function-call' &&
                      m.functionCallId === event.functionCallId,
                  )?.id
                if (existing) {
                  onPatchMessage(conversationId, existing, (row) => ({
                    pendingApproval: event.pendingApproval,
                    running: !event.pendingApproval,
                    ...(event.pendingApproval
                      ? heldCall(event, row as FunctionCallMessage)
                      : {}),
                    functionCallId: event.functionCallId,
                    sessionId: event.sessionId,
                    namespace: event.namespace,
                    ...(event.calledNamespace
                      ? { calledNamespace: event.calledNamespace }
                      : {}),
                    eachTime: event.eachTime,
                    described: event.described,
                    filesystemAccess: event.filesystemAccess,
                  }))
                  fcallId = existing
                  break
                }
              }
              if (assistantId) {
                onPatchMessage(conversationId, assistantId, {
                  streaming: false,
                })
                assistantId = null
                assistantBuffer = ''
              }
              const msg: FunctionCallMessage = {
                id: uid(),
                role: 'function-call',
                functionId: event.functionId,
                input: event.input,
                inputExcerpt: event.pendingApproval,
                running: !event.pendingApproval,
                pendingApproval: event.pendingApproval,
                functionCallId: event.functionCallId,
                sessionId: event.sessionId,
                namespace: event.namespace,
                calledNamespace: event.calledNamespace,
                eachTime: event.eachTime,
                described: event.described,
                filesystemAccess: event.filesystemAccess,
                createdAt: Date.now(),
              }
              fcallId = msg.id
              if (event.functionCallId)
                fcallMap.set(msg.id, event.functionCallId)
              onAppendMessage(conversationId, msg)
              break
            }
            case 'fcall-end': {
              // Prefer targeting by functionCallId (parallel batches end out
              // of order; the row may also be an entry-derived segment).
              const targetId: string | null = event.functionCallId
                ? ([...fcallMap.entries()].find(
                    ([, fcid]) => fcid === event.functionCallId,
                  )?.[0] ??
                  messagesRef.current.find(
                    (m) =>
                      m.role === 'function-call' &&
                      m.functionCallId === event.functionCallId,
                  )?.id ??
                  null)
                : fcallId
              if (!targetId) break
              onPatchMessage(conversationId, targetId, {
                output: event.output,
                durationMs: event.durationMs,
                running: false,
                pendingApproval: false,
              })
              fcallMap.delete(targetId)
              if (targetId === fcallId) fcallId = null
              break
            }
            case 'fcall-approval-cleared': {
              const clearedId =
                [...fcallMap.entries()].find(
                  ([, fcid]) => fcid === event.functionCallId,
                )?.[0] ??
                messagesRef.current.find(
                  (m) =>
                    m.role === 'function-call' &&
                    m.functionCallId === event.functionCallId,
                )?.id
              if (clearedId) {
                const cleared = messagesRef.current.find(
                  (m): m is FunctionCallMessage =>
                    m.id === clearedId && m.role === 'function-call',
                )
                onPatchMessage(conversationId, clearedId, {
                  pendingApproval: false,
                  // Allowed calls execute now; their result pairs in from
                  // the transcript and flips running back off. A release
                  // that arrives after that result must not flip it on.
                  ...(event.running && !(cleared && isCallSettled(cleared))
                    ? { running: true }
                    : {}),
                })
              }
              break
            }
            case 'assistant-token': {
              if (!assistantId) {
                const msg: AssistantMessage = {
                  id: uid(),
                  role: 'assistant',
                  content: '',
                  model,
                  streaming: true,
                  createdAt: Date.now(),
                }
                assistantId = msg.id
                assistantBuffer = ''
                onAppendMessage(conversationId, msg)
              }
              assistantBuffer += event.token
              onPatchMessage(conversationId, assistantId, {
                content: assistantBuffer,
              })
              break
            }
            case 'assistant-end': {
              if (assistantId) {
                onPatchMessage(conversationId, assistantId, {
                  streaming: false,
                })
              }
              setIsStreaming(false)
              setTurnPhase(null)
              assistantId = null
              assistantBuffer = ''
              break
            }
            case 'compaction': {
              const compactionContent =
                event.mode === 'sync'
                  ? `compacted ${event.tokensBefore.toLocaleString()} tokens before continuing`
                  : `compacted ${event.tokensBefore.toLocaleString()} tokens (background)`
              const marker: SystemMessage = {
                id: uid(),
                role: 'system',
                kind: 'compaction',
                content: compactionContent,
                tone: 'info',
                summaryText: event.summaryText,
                tokensBefore: event.tokensBefore,
                createdAt: Date.now(),
              }
              onAppendMessage(conversationId, marker)
              announcer.announce(compactionContent)
              break
            }
            case 'turn-status': {
              order.arrived()
              // The harness has the message. Any turn of the chat can have started.
              if (event.phase !== 'started') kept.done()
              // `queued` renders in the queued-messages strip, not the waiting indicator.
              setTurnPhase(event.phase === 'queued' ? null : event.phase)
              if (event.phase === 'queued' || event.phase === 'accepted') {
                void keepPlace()
              }
              // The harness resolved a `lowest` request: show what it chose,
              // and later turns send it like any picked effort.
              if (event.reasoningEffort) {
                handleThinkingLevelChange(event.reasoningEffort)
              }
              break
            }
            case 'stop-reason': {
              // The chat moved to another harness: its notice replaces the failure card.
              if (event.code === 'harness_mismatch') {
                // Nothing was stored: the text goes back so it can be sent again.
                sendFailed = true
                restoreDraft(payload)
                back = Promise.resolve(true)
                giveBack()
                void harnessSwitch.followMove(event.message ?? '')
                break
              }
              // The reader stopped this turn themselves: the composer already
              // said so by returning to Send, and a card restating it under
              // the partial reply is noise.
              if (event.reason === 'aborted' && stopSeenRef.current) break
              if (event.message?.startsWith(KICKOFF_FAILED_PREFIX)) {
                const unsent = await putBackOnce(
                  `could not send the message${event.message.slice(KICKOFF_FAILED_PREFIX.length)}`,
                )
                if (unsent) sendFailed = true
                // It arrived, and only the answer to the send was lost: the
                // turn runs, and nothing has failed.
                if (unsent || event.code === CONNECTION_LOST) break
              }
              let noticeContent = formatStopReason(event.reason, event.message)
              if (event.partialResultAvailable) {
                noticeContent +=
                  ' Partial output above was preserved and may be incomplete.'
              }
              // A failed turn renders as the diagnosis card even before the
              // transcript's structured record lands; the summary is all the
              // live event carries, so the card classifies from that.
              const failed = event.reason === 'error'
              const notice: SystemMessage = {
                id: event.entryId ?? uid(),
                role: 'system',
                kind: failed ? 'turn-failure' : 'notice',
                content: noticeContent,
                tone: failed ? 'error' : 'warn',
                ...(failed
                  ? {
                      failure: {
                        ...(event.message ? { summary: event.message } : {}),
                        ...(event.partialResultAvailable
                          ? { partialResultAvailable: true }
                          : {}),
                      },
                    }
                  : {}),
                // The transcript owns the authoritative lifecycle notice under
                // this id. Event delivery is unordered, so a late live
                // fallback may fill a gap but must not overwrite that record.
                provisional: true,
                createdAt: Date.now(),
              }
              onAppendMessage(conversationId, notice)
              if (event.reason === 'error') {
                announcer.announceAssertive(noticeContent)
              } else {
                announcer.announce(noticeContent)
              }
              break
            }
          }
          if (
            event.kind === 'fcall-start' ||
            event.kind === 'assistant-token' ||
            event.kind === 'thought-start'
          ) {
            setIsStreaming(true)
            // Content arrived — the pre-content phase line is over.
            setTurnPhase(null)
          }
        }
        // NOTE: an aborted generator also exits the loop without throwing;
        // the stop/rescue cases are filtered below via stopSeenRef and the
        // strip emptying when the session leaves `working`.
        streamEndedNormally = true
      } catch (err) {
        streamFailed = true
        if (!isAbortError(err)) {
          console.warn('[chat] stream errored', err)
          // A dead send must never be silent: without this notice the user
          // sees only their message and an eternal waiting indicator.
          const detail = errText(err)
          const answered = assistantId || thoughtId || fcallId
          if (
            !answered &&
            (await putBackOnce(`could not send the message — ${detail}`))
          )
            return
          const noticeContent = `send failed — ${detail}`
          const notice: SystemMessage = {
            id: uid(),
            role: 'system',
            kind: 'turn-failure',
            content: noticeContent,
            tone: 'error',
            failure: { summary: 'The message could not be sent.' },
            technicalDetails: { code: SEND_FAILED_CODE, detail },
            createdAt: Date.now(),
          }
          onAppendMessage(conversationId, notice)
          announcer.announceAssertive(noticeContent)
        }
      } finally {
        if (thoughtId) {
          onPatchMessage(conversationId, thoughtId, { streaming: false })
        }
        if (fcallId) {
          onPatchMessage(conversationId, fcallId, { running: false })
        }
        if (assistantId) {
          onPatchMessage(conversationId, assistantId, { streaming: false })
        }
        setIsStreaming(false)
        setTurnPhase(null)
        // After a Stop only the answer to the send says whether it went out.
        if (streamEndedNormally && !sendFailed && !controller.signal.aborted) {
          spendKeep()
        }
        // Turn finished cleanly with messages still parked: the harness is
        // delivering them now — flip the strip's rows to `delivering…`.
        if (
          streamEndedNormally &&
          !stopSeenRef.current &&
          queuedStripCountRef.current > 0
        ) {
          setDrainingQueue(true)
        }
        abortRef.current = null
        // A Stop ends the stream, not the send: the backend says how it went.
        if (controller.signal.aborted && !streamFailed)
          sent.later = ended.then(async (error) => {
            if (!error) return
            const back = await putBackOnce(
              `could not send the message — ${error.message}`,
            )
            if (!back) spendKeep()
          })
      }
    },
    [
      imported,
      workingDirEnabled,
      conversationsCtx,
      putDraftBack,
      inSideChat,
      asTyped,
      conversation.id,
      conversation.agentProfile,
      conversation.hydrated,
      conversation.model,
      conversation.skills,
      conversation.workingDir,
      conversation.parentId,
      harnessId,
      readOnly,
      effectiveModel,
      sendSpeed,
      sendThinkingLevel,
      sendModelOptions,
      handleThinkingLevelChange,
      effectiveSystemPrompt,
      sessionId,
      contextWindow,
      backend,
      approvalEnabled,
      approvalSessionMatcher,
      announcer,
      ensureSession,
      unsentInNoProject,
      isStreaming,
      serverWorking,
      onAppendMessage,
      onPatchMessage,
      onCompactConversation,
      folderForSend,
      markQuoteSent,
      sideLocked,
      sideLockedModel,
      harnessSwitch.followMove,
      modeSettled,
      keepText,
      archive,
      conversation.draft,
      onUsed,
      beginFirstSend,
      setServerQueued,
      stopAndHold,
    ],
  )
  const sendMessage = useCallback(
    async (
      payload: ComposerSubmitPayload,
      order: SendInOrder,
      requeued?: { clearBehind?: string },
    ) => {
      const sent = {
        settled: beginChatSend(conversation.id),
        later: null as Promise<unknown> | null,
      }
      const conversationId = conversation.id
      const messageId = payload.autoFix ? newAutoFixMessageId() : newMessageId()
      // The composer is empty from here on, and files can upload for long: a reload
      // meanwhile brings the message back.
      const id = predictedUserEntryId(messageId)
      const quote = sendingQuoteRef.current?.prefix
      const lead = quote && payload.text.startsWith(quote) ? quote.length : 0
      // A new chat's first message is held with the chat itself (`held-message`).
      const kept = isNewChat
        ? nothingKept
        : keepMessage({
            id,
            conversationId,
            text: payload.text.slice(lead),
            attachments: shiftOffsets(payload.attachments, -lead),
          })
      let back = false
      const isBack = () => {
        if (back || !kept.open) return
        back = true
        void cameBack(conversationId, kept, (onWords) =>
          saveDraftWhole(conversationId, onWords),
        )
      }
      try {
        await submitUnderWay(
          payload,
          order,
          requeued,
          sent,
          messageId,
          kept,
          isBack,
        )
      } finally {
        if (sent.later) void sent.later.finally(sent.settled)
        else sent.settled()
        if (!back && kept.open) {
          void askWhetherArrived(
            kept,
            async () => await backend.hasMessage?.(conversationId, id),
          )
        }
      }
    },
    [submitUnderWay, conversation.id, isNewChat, backend, saveDraftWhole],
  )
  const submit = useCallback(
    (
      payload: ComposerSubmitPayload,
      /** It waited in the queue before, in front of this `/clear` if any. */
      requeued?: { clearBehind?: string },
    ) => {
      const compacts =
        harnessSendRef.current.compact &&
        parseCompactCommand(payload.text.trim()) !== null
      return sendInOrder(conversation.id, !requeued && !compacts, (order) =>
        sendMessage(payload, order, requeued),
      )
    },
    [sendMessage, conversation.id],
  )
  useKeptEdit({
    conversationId:
      backend.id === 'real' && !isNewChat && conversation.hydrated !== false
        ? conversation.id
        : null,
    listQueued: backend.listQueued,
    removeQueued: heldQueue.takeOut,
    // Not into another message that is being changed.
    editable: browsedQueuedId === null ? queuedForEdit : NOTHING_TO_EDIT,
    saveDraft: saveDraftWhole,
    open: (id, edit) => {
      reopenedEditsRef.current.add(id)
      keepEdit(conversation.id, id, edit)
      setEditQueuedRequest((last) => ({
        id,
        nonce: (last?.nonce ?? 0) + 1,
        edit,
      }))
    },
    keepAsDraft: (id, edit, unsure, wordsSaved) => {
      // The draft can have some of it: the page went away while it was being saved.
      const missing = missingFromDraft(
        { id: 'edit', ...edit },
        {
          text: conversationsCtx?.getDraftText(id) ?? '',
          attachments: conversationsCtx?.getDraftAttachments(id) ?? [],
        },
        wordsSaved,
      )
      if (missing) keepQueuedAsDraft(id, missing, unsure ? 'unsure' : 'edit')
      else if (unsure)
        onAppendMessage(id, makeSystemNotice(EDIT_UNSURE, 'warn'))
    },
  })
  useKeptMessages({
    conversationId:
      backend.id === 'real' &&
      conversationsCtx &&
      !isNewChat &&
      conversation.hydrated !== false
        ? conversation.id
        : null,
    // Its first message is held with the chat itself (`held-message`).
    isNew: false,
    isThere: () => true,
    hasMessage: backend.hasMessage,
    draft: (id) => ({
      text: conversationsCtx?.getDraftText(id) ?? '',
      attachments: conversationsCtx?.getDraftAttachments(id) ?? [],
    }),
    putBack: (id, copy) => {
      putBack(id, [copy])
      refillComposers(id)
    },
    clearDraft: (id) => {
      conversationsCtx?.setDraftText(id, '')
      conversationsCtx?.setDraftAttachments(id, [], { reason: 'submit' })
      refillComposers(id)
    },
    saveDraft: saveDraftWhole,
    tell: (id, copy, unsure, lostFiles) => {
      if (unsure) rememberUnsure(copy)
      onAppendMessage(id, {
        ...makeSystemNotice(
          [
            unsure
              ? 'The page was closed while your message was being sent. It is back in the composer, but it may have arrived: look before you send it again.'
              : 'The page was closed before your message was sent. It is back in the composer.',
            ...(lostFiles.length > 0
              ? [`Attach again: ${lostFiles.join(', ')}.`]
              : []),
          ].join(' '),
          'warn',
        ),
        ...(lostFiles.length > 0 ? { namesFiles: true } : {}),
      })
    },
  })

  // Includes session creation, attachment preparation/uploads, queue sends
  // and /compact, before any server working/streaming event can arrive.
  // A side chat's pending quote goes out ahead of the question, in the
  // blockquote its transcript later shows as a card.
  const sideQuote = side?.quote ?? null
  // What a command was asked for may take a moment: then the chat is sent to
  // as it is by then.
  const submitRef = useRef(submit)
  submitRef.current = submit
  const onQuoteSent = side?.onQuoteSent
  const submitWithQuote = useCallback(
    async (
      payload: ComposerSubmitPayload,
      requeued?: { clearBehind?: string },
      onLocalResume?: () => void,
    ) => {
      const stopsBefore = stops.get(conversation.id) ?? 0
      const message = messageRef.current?.trim() === payload.text
      messageRef.current = null
      // Where chats can be forked it is never a message to the agent.
      const fork = message ? null : parseForkCommand(payload.text)
      if (fork && realBackend && !forksKnown) {
        // Also after a list that could not be read.
        void refreshHarnessCatalog()
        await composerCleared()
        putDraftBack(payload)
        forkFailedRef.current(
          'The chat is still loading. Send /fork again in a moment.',
        )
        return
      }
      if (fork && forksHere) {
        await composerCleared()
        // Files stay in this chat's composer.
        if (payload.attachments.length > 0) {
          putDraftBack({ ...payload, text: '' })
        }
        if (!(await forkFromHere(fork.words))) {
          putDraftBack({ text: payload.text, attachments: [] })
        }
        return
      }
      const command = message
        ? null
        : runChatCommandRef.current(payload, onLocalResume)
      if (command) {
        if (await command) return
        // A Stop while it was looked up holds this back too.
        if ((stops.get(conversation.id) ?? 0) !== stopsBefore) {
          await composerCleared()
          putDraftBack(payload)
          onAppendMessage(
            conversation.id,
            makeSystemNotice(pulledBackNotice(1)),
          )
          return
        }
      }
      if (!sideQuote) return submitRef.current(payload, requeued)
      const prefix = sideChatQuote(sideQuote.text, sideQuote.full)
      sendingQuoteRef.current = {
        prefix,
        sent: () => onQuoteSent?.(sideQuote),
      }
      try {
        // The chips' places were measured in the question alone.
        await submitRef.current(
          {
            ...payload,
            text: prefix + payload.text,
            attachments: shiftOffsets(payload.attachments, prefix.length),
          },
          requeued,
        )
      } finally {
        // Blocked, turned away or failed before it went out: the quote stays.
        sendingQuoteRef.current = null
      }
    },
    [
      sideQuote,
      onQuoteSent,
      conversation.id,
      putDraftBack,
      onAppendMessage,
      forksHere,
      forkFromHere,
      realBackend,
      forksKnown,
    ],
  )
  // A send is under way. Between the session's creation and the message in
  // the transcript the chat still looks new.
  const [sending, setSending] = useState(false)
  const handleSubmit = useStableCallback(
    withScreenWakeLock(
      async (
        payload: ComposerSubmitPayload,
        requeued?: { clearBehind?: string },
      ) => {
        let open = true
        const handedOver = () => {
          if (!open) return
          open = false
          setPreparing((count) => count - 1)
        }
        setSending(true)
        setPreparing((count) => count + 1)
        handedOverRef.current = handedOver
        sendsRef.current += 1
        try {
          await submitWithQuote(payload, requeued, handedOver)
        } finally {
          sendsRef.current -= 1
          handedOver()
          setSending(false)
        }
      },
    ),
  )
  useResumedSetup(
    conversation.draft &&
      !side &&
      !submitBlocked &&
      connectionState === 'connected' &&
      // Until the list is read, nobody knows whether it has started after all.
      !conversationsCtx?.conversationsLoading &&
      !conversationsCtx?.conversationsError &&
      effectiveModel
      ? conversation.id
      : null,
    () => {
      const { id } = conversation
      const found = takeWhole(
        id,
        conversationsCtx?.getDraftText(id) ?? '',
        conversationsCtx?.getDraftAttachments(id) ?? [],
      )
      if (!found) return false
      const { message, rest } = found
      conversationsCtx?.setDraftText(id, rest.text)
      conversationsCtx?.setDraftAttachments(id, rest.attachments, {
        reason: 'submit',
      })
      refillComposers(id)
      void handleSubmit(message)
      return true
    },
  )
  const tellNotSent = useCallback(
    (why: HeldDropReason) => {
      const text =
        why === 'replaced'
          ? 'Your message was not sent, because its box was replaced first. It is kept as your draft.'
          : `${
              why === 'failed'
                ? 'the switch did not happen'
                : 'the chat cannot send right now'
            }, so your message was not sent. It is still in the composer.`
      onAppendMessage(conversation.id, makeSystemNotice(text, 'warn'))
      announceAssertive(text)
    },
    [onAppendMessage, conversation.id, announceAssertive],
  )

  /** The message box's own sends; what was added from another app is dealt with. */
  const submitComposer = useCallback<typeof handleSubmit>(
    (payload) => {
      // A side chat has no list, and what it sends isn't from there.
      if (!side) hideAddedSharedIn()
      return handleSubmit(payload)
    },
    [handleSubmit, side],
  )

  const permissionMode = approvalEnabled
    ? (approvalSettings.mode ?? 'stored')
    : null
  // What a chat that was started from here should say itself.
  const tellBackgroundStart = useCallback(
    ({ chatId, state, reason, unsure, notices }: BackgroundStart) => {
      if (state === 'deleted') return
      for (const text of notices)
        onAppendMessage(chatId, makeSystemNotice(text, 'warn'))
      if (reason !== undefined)
        onAppendMessage(
          chatId,
          makeSystemNotice(
            `${unsure ? 'the message may have been sent' : 'nothing was sent'}: ${reason}`,
            'error',
          ),
        )
    },
    [onAppendMessage],
  )
  const severalChosen = useSeveralModels(conversation.id)
  const canAskSeveral =
    onOpenNextChat !== undefined &&
    conversation.draft === true &&
    !side &&
    !readOnly &&
    !conversation.parentId &&
    // Its profile's model would answer in every one of them.
    !modelLocked &&
    conversationsCtx !== null &&
    backend.queueMessage !== undefined
  const severalNow = useMemo(
    () =>
      severalChosen && effectiveModel
        ? withOwn(severalChosen, {
            harness: harnessId,
            model: effectiveModel,
            thinkingLevel,
            speed,
            modelOptions: conversation.modelOptions,
          })
        : severalChosen,
    [
      severalChosen,
      harnessId,
      effectiveModel,
      thinkingLevel,
      speed,
      conversation.modelOptions,
    ],
  )
  /** False when this chat asks one model, or the text is a command. */
  const submitToSeveral = useCallback(
    (payload: ComposerSubmitPayload): boolean => {
      const send = backend.queueMessage
      if (!canAskSeveral || !severalNow || !conversationsCtx || !send)
        return false
      // Only the open chat can look a command up.
      if (startsWithCommand(payload.text)) return false
      const { harness } = harnessSendRef.current
      hideAddedSharedIn()
      void askSeveralAwake(
        payload,
        { ...conversationNowRef.current, harness: harnessId },
        severalNow,
        (id) =>
          harnessCatalog.harnesses.find((entry) => entry.id === id)
            ?.capabilities.profiles ?? id === DEFAULT_HARNESS_ID,
        {
          chats: conversationsCtx,
          send,
          hasMessage: backend.hasMessage,
          modelOf: ({ harness: runner = harnessId, model }) =>
            (runner === harnessId
              ? modelOptions.find((option) => option.id === model)
              : undefined) ??
            (model && chatCaps.harnessModels
              ? readHarnessModel(runner, model)
              : undefined),
          harnessOf: (chat) => (harness ? chat.harness : undefined),
          keepsOptions: (chat) =>
            agentKeeps(chat.harness ?? harnessId, chatCaps.optionHarnesses),
          permissionMode,
          skills: chatSkillsRef.current,
          onStart: tellBackgroundStart,
        },
      )
      return true
    },
    [
      canAskSeveral,
      severalNow,
      conversationsCtx,
      backend,
      harnessCatalog,
      harnessId,
      modelOptions,
      chatCaps.harnessModels,
      chatCaps.optionHarnesses,
      permissionMode,
      tellBackgroundStart,
    ],
  )
  const submitFromComposer = useStableCallback(
    (payload: ComposerSubmitPayload) =>
      submitToSeveral(payload) ? undefined : submitComposer(payload),
  )
  const submitInBackground = useCallback(
    (payload: ComposerSubmitPayload, to: 'new' | 'next' = 'new') => {
      if (submitToSeveral(payload)) return
      const from = conversationNowRef.current
      // Read before the send, which can move this chat in the list.
      const order =
        to === 'next' && !owesWorkRef.current() ? chatOrder(from.id) : null
      const chat = {
        ...from,
        model: effectiveModel ?? from.model,
        // An agent that keeps its options has them already.
        ...(optionsWithAgent ? { modelOptions: undefined } : {}),
      }
      const command = startsWithCommand(payload.text)
      const send = backend.queueMessage
      // The box is empty by now, so whatever can't start in the background is
      // sent as always: a chat that has started, a command. Without a model,
      // or before the list of them is read, that waits or says so here.
      const unread =
        !chatCaps.harnessModels && (catalogLoading || modelOptions.length === 0)
      // So does a file that came back by name only: its bytes are read there.
      const stays =
        command ||
        (from.draft &&
          (!chat.model || unread || payload.attachments.some(isNameOnly))) ||
        // Without its place in a list nobody can say which one is next.
        (to === 'next' && !order?.includes(from.id))
      if (!from.draft || stays || !conversationsCtx || !send) {
        const leaves = !stays && onOpenNextChat !== undefined
        void submitComposer(payload)
        if (leaves) onOpenNextChat(chat, chatBeside(from.id, 1, { order }))
        return
      }
      hideAddedSharedIn()
      const { harness } = harnessSendRef.current
      // Goes on without this view, which the next chat takes the place of.
      void startAwake(payload, [chat], {
        chats: conversationsCtx,
        send,
        hasMessage: backend.hasMessage,
        // A list that isn't read yet doesn't make the model gone.
        modelOf: ({ model }) =>
          modelOptions.find((option) => option.id === model) ??
          (model && chatCaps.harnessModels
            ? readHarnessModel(harnessId, model)
            : undefined),
        harnessOf: () => harness,
        keepsOptions: () => agentKeepsOptions,
        permissionMode,
        skills: chatSkillsRef.current,
      }).then(([start]) => {
        if (start.state === 'deleted') return
        tellBackgroundStart(start)
        noticeBackgroundStart({
          chatId: chat.id,
          title: payload.text,
          reason: start.reason,
          unsure: start.unsure,
        })
      })
      onOpenNextChat?.(chat)
    },
    [
      submitComposer,
      optionsWithAgent,
      onOpenNextChat,
      conversationsCtx,
      backend,
      effectiveModel,
      modelOptions,
      catalogLoading,
      chatCaps.harnessModels,
      harnessId,
      agentKeepsOptions,
      permissionMode,
      submitToSeveral,
      tellBackgroundStart,
    ],
  )

  // An untouched original going back to the queue is not a new ask: a side
  // chat's pending quote stays for the next deliberate send.
  const resendOriginal = useMemo(() => withScreenWakeLock(submit), [submit])
  // Editing a queued message (`useQueuedEdits`) sends through here.
  sendQueuedEditRef.current = (payload, reason, id) =>
    void (reason === 'original' ? resendOriginal : handleSubmit)(
      {
        ...payload,
        // It waits as it did, whatever the setting says by now.
        opposite: afterTurnRef.current.has(id) !== waitsForTurn(followUp),
      },
      { clearBehind: clearBehindRef.current.get(id) },
    )
  // How the side panel hands this chat's agent an instruction: sent now, or
  // put in this chat's draft (the composer remounts to pick it up). The
  // composer buses are global, so neither goes through them.
  // A chat that cannot send now (no model, setup missing) gets the text as
  // a draft instead, so the click is never silently lost; a draft adds to
  // what was already typed.
  const askAgent = useCallback(
    (text: string, send: boolean, autoFix = false) => {
      if (send && !submitBlockedRef.current) {
        void handleSubmit({ text, attachments: [], autoFix })
        return
      }
      const typed = conversationsCtx?.getDraftText(conversation.id) ?? ''
      const next = appendTask(typed, text)
      if (next === typed) return
      conversationsCtx?.setDraftText(conversation.id, next)
      setComposerGeneration((generation) => generation + 1)
    },
    [handleSubmit, conversationsCtx, conversation.id],
  )

  const handleStop = useStableCallback(() => {
    if (isChatStarting(conversation.id)) {
      // Nothing runs yet: the send sees this and gives the message back.
      stops.set(conversation.id, (stops.get(conversation.id) ?? 0) + 1)
      stopChatStart(conversation.id)
      return
    }
    if (readOnly || stopRequestedRef.current) return
    // One is enough: a second would stop what waits for the first.
    if (isStopGoingOut(conversation.id)) return
    stopRequestedRef.current = true
    stopSeenRef.current = true
    stops.set(conversation.id, (stops.get(conversation.id) ?? 0) + 1)
    setHeldSendDrops((count) => count + 1)
    setStopping(true)
    setStopRequested(true)
    setStopHolds(!!stopAndHold)
    abortRef.current?.abort()
    // A queued message the composer is releasing unchanged must not start
    // a turn after this Stop; it goes to the draft instead.
    queuedEdits.stopped()
    // Re-enable the button if the stop RPC fails while the server still
    // reports working — otherwise `stopping` never clears (the reset
    // effect waits on the indicator) and the user can't retry.
    const notStopped = () => {
      stopRequestedRef.current = false
      setStopping(false)
      setStopRequested(false)
    }
    const notHeld = () =>
      onAppendMessage(conversation.id, makeSystemNotice(QUEUE_NOT_HELD, 'warn'))
    // A message sent before the harness has the stop would be stopped with the rest.
    const stopServer = async () => {
      const stopped = stopAndHold
        ? stopAndHold(sessionId, openSends(conversation.id)).catch(notStopped)
        : backend.abortRun?.(sessionId).catch(notStopped)
      if (stopped) {
        // A reload before the harness has it would let the reply run on.
        holdReload(stopped)
        void stopped.then((held) => {
          if (held === false) notHeld()
        })
        await Promise.race([
          stopped,
          new Promise((resolve) => setTimeout(resolve, STOP_ANSWERS_MS)),
        ])
      }
      endStop(conversation.id)
    }
    // Stop means stop: what the person queued is not sent on its own after
    // it, so it comes back to the composer (`stop-queued`). It has to leave
    // the queue BEFORE the stop lands, or the cancelled turn drains it into
    // the chat as a message nothing will answer. What `stopAndHold` holds
    // stays: that leaves the messages of a client that shows no held ones.
    // It does not wait for a queue nobody has read.
    const removeQueued = backend.removeQueued
    // What is being removed is not taken back, but the stop waits until it is
    // out of the queue, for the same reason.
    const inStrip = stopPullBackRef.current.filter(
      (row) => !preparingSends.has(row.id) && (!stopAndHold || !row.canHold),
    )
    const queued = inStrip.filter((row) => !removals.has(row.id))
    const removing = inStrip.flatMap((row) => removals.get(row.id) ?? [])
    const listQueued =
      stopAndHold || queueKnownRef.current ? undefined : backend.listQueued
    const own = new Set([
      ...queuedDraftsRef.current.map((d) => d.id),
      ...messagesRef.current.map((m) => m.id),
    ])
    const stays = serverQueuedRef.current.some(
      (row) =>
        !row.held &&
        row.plain === false &&
        !(stopAndHold && row.canHold) &&
        isPersonQueuedRow(row) &&
        !own.has(row.id),
    )
    // Else the reading below finds it.
    if (stays && !listQueued) notHeld()
    if (
      !removeQueued ||
      !conversationsCtx ||
      (inStrip.length === 0 && !listQueued)
    ) {
      beginStop(conversation.id)
      void stopServer()
      return
    }
    const conversationId = conversation.id
    // Asked while the connection is down, the queue would only time out.
    const online = Promise.resolve(backend.connected?.())
    const taking: typeof queued = []
    const takeBack = async (rows: typeof queued) => {
      await online
      // Saved first, then taken out: from there on they are in no queue, and
      // the page can go away at any moment. After an outage it reloads.
      taking.push(
        ...rows.filter(
          (row) =>
            !backInComposer.has(row.id) &&
            !unsureCopies.has(row.id) &&
            !isClearCommand(row.text),
        ),
      )
      if (rows.length > 0) {
        const { getDraftText, getDraftAttachments } = conversationsCtx
        await Promise.race([
          conversationsCtx.saveDraftNow(conversationId, {
            text: draftWithPulledBack(getDraftText(conversationId), taking),
            attachments: filesWithPulledBack(
              getDraftAttachments(conversationId),
              taking,
            ),
          }),
          new Promise((resolve) => setTimeout(resolve, STOP_SAVES_DRAFT_MS)),
        ])
      }
      return pullBackQueued(rows, async (id) => {
        const queueing = queueingSends.get(id)
        const removed = await removeQueued(conversationId, id)
        if (removed !== false || !queueing) return removed
        // The harness hadn't stored it yet: once it answers, it has.
        await answered(queueing)
        return removeQueued(conversationId, id)
      })
    }
    // What the console does not know of, after an outage: read now, but Stop
    // does not wait long for it once it can go out itself. A message being
    // edited is the composer's.
    const known = [...inStrip, ...queuedDraftsRef.current].map((row) => row.id)
    const takeBackUnknown = async () => {
      await online
      const rows = await Promise.race([
        listQueued?.(conversationId).catch(() => undefined),
        new Promise<undefined>((resolve) =>
          setTimeout(resolve, STOP_READS_QUEUE_MS),
        ),
      ])
      if (!rows) {
        onAppendMessage(
          conversationId,
          makeSystemNotice(QUEUE_NOT_CHECKED, 'warn'),
        )
      }
      const seen = new Set([...known, ...messagesRef.current.map((m) => m.id)])
      const theirs = (rows ?? []).filter(
        (row) =>
          !row.held &&
          isPersonQueuedRow(row) &&
          !seen.has(row.id) &&
          !removals.has(row.id),
      )
      // The preview has the words alone: one with files would lose them here.
      const whole = theirs.filter((row) => row.plain !== false)
      if (whole.length < theirs.length) notHeld()
      return takeBack(whole)
    }
    // Out of the strip now: the indicator just went idle, and the end-of-turn
    // flush would show them in the chat as sent.
    const pulling = new Set(queued.map((row) => row.id))
    setQueuedDrafts((drafts) => drafts.filter((d) => !pulling.has(d.id)))
    // Out of the queue and not in the draft yet: nowhere else, meanwhile.
    const settled = beginChatSend(conversationId)
    // A message sent before the stop is out would be stopped with the rest.
    beginStop(conversationId)
    const isOut = Promise.all([
      takeBack(queued),
      ...(listQueued ? [takeBackUnknown()] : []),
    ])
      .then((parts) => {
        const outcome = {
          restored: parts.flatMap((part) => part.restored),
          kept: parts.flatMap((part) => part.kept),
          unsure: parts.flatMap((part) => part.unsure),
        }
        // `/clear` is no words of the person's: the chat waits for the next
        // message again instead.
        const isClear = (row: QueuedRow) => isClearCommand(row.text)
        if ([...outcome.restored, ...outcome.unsure].some(isClear)) {
          armFreshSession(conversationId)
        }
        const isBack = (row: QueuedRow) =>
          backInComposer.has(row.id) || isClear(row)
        const kept = outcome.kept.filter(
          (row) => !isBack(row) && !unsureCopies.has(row.id),
        )
        const back = [...outcome.restored, ...outcome.unsure].filter(
          (row) => !isBack(row),
        )
        const unsure = outcome.unsure.filter((row) => !isBack(row))
        let typed = conversationsCtx.getDraftText(conversationId) ?? ''
        const attached = [
          ...(conversationsCtx.getDraftAttachments(conversationId) ?? []),
        ]
        const restored: typeof back = []
        // Last those with a copy, which can also stand in another row: the
        // same words, sent again.
        for (const row of [
          ...back.filter((r) => !unsureCopies.has(r.id)),
          ...back.filter((r) => unsureCopies.has(r.id)),
        ]) {
          const copy = unsureCopies.get(row.id)
          // It may still wait in the queue: the next Stop finds it there.
          if (!copy && unsure.includes(row)) rememberUnsure(row)
          const missing = copy
            ? missingFromComposer(copy, typed, attached)
            : row
          if (!missing) continue
          restored.push(missing)
          typed = draftWithPulledBack(typed, [missing])
          attached.push(...(missing.attachments ?? []))
        }
        // These already went to the agent: shown as sent, as the flush would.
        for (const row of kept) {
          if (row.draft) onAppendMessage(conversationId, row.draft)
        }
        for (const row of back) {
          if (unsure.includes(row)) continue
          backInComposer.add(row.id)
          unsureCopies.delete(row.id)
          if (keptInQueue.delete(row.id)) setKeepsHistory(conversationId, true)
        }
        if (back.length === 0) return
        if (restored.length > 0) {
          turnDrafts.add(conversationId)
          putBack(conversationId, restored)
          stopPutsTextBack()
          flushSync(() => refillComposers(conversationId))
        }
        const sure = back.length - unsure.length
        if (sure > 0) {
          onAppendMessage(
            conversationId,
            makeSystemNotice(pulledBackNotice(sure)),
          )
        }
        if (unsure.length > 0) {
          onAppendMessage(
            conversationId,
            makeSystemNotice(unsureNotice(unsure.length), 'warn'),
          )
        }
      })
      .finally(settled)
      .finally(async () => {
        await Promise.allSettled(removing)
        void stopServer()
      })
    // And the draft as it is then: with what was typed meanwhile, and without
    // what had gone to the agent after all.
    const saveAsItIs = async () => {
      await isOut
      if (taking.length === 0) return
      for (let i = 0; i < SAVE_TRIES; i += 1) {
        if (await conversationsCtx.saveDraftNow(conversationId)) return
        await new Promise((resolve) => setTimeout(resolve, SAVE_AGAIN_MS))
      }
    }
    holdReload(saveAsItIs())
  })

  // Rescue a parked stream loop: the session hit a terminal error server-side
  // (status-changed arrives on the session-directory subscription) but the
  // local `for await` is still waiting on a turn-completed that may never
  // come. Abort locally — the generator returns silently on abort, and the
  // red notice renders from the transcript's durable `error` entry.
  useEffect(() => {
    if (isStreaming && conversation.status === 'error') {
      abortRef.current?.abort()
    }
  }, [isStreaming, conversation.status])

  // One derived visual state covers both the locally initiated stream and
  // durable transcript updates received in another tab. Motion may retain the
  // previous surface briefly, but protocol truth changes here immediately.
  const turnVisualState = useMemo(
    () =>
      deriveTurnVisualState(
        // In the list's order: a sent message is stored after the calls made
        // beside it, and would hide that one of them still runs.
        withSentInPlace(messages),
        streamingIndicator || messageGoes,
      ),
    [messages, messageGoes, streamingIndicator],
  )
  const isThinking = turnVisualState.showWaiting
  // A question card is up and only the person can move the chat on: the
  // status line says so, holding still, instead of timing a model that is
  // not what the chat waits on (the sidebar row says the same).
  const waitingOnAnswer = useMemo(
    () => isWaitingOnAnswer(conversation, streamingIndicator),
    [conversation, streamingIndicator],
  )
  // Question cards still waiting on the person: the list keeps them mounted
  // and offers a jump to any that scrolled out of view.
  // Questions being dismissed from the notice: out of its count at once,
  // while the harness settles them. Keyed to the chat they belong to.
  const [dismissing, setDismissing] = useState<{
    sessionId: string
    ids: ReadonlySet<string>
  }>(() => ({ sessionId: conversation.id, ids: new Set() }))
  const dismissedQuestions =
    dismissing.sessionId === conversation.id ? dismissing.ids : undefined
  const waitingQuestions = useAwaitingQuestions({
    backend,
    sessionId: conversation.id,
    messages: shownMessages,
    waitingOnAnswer,
    dismissed: dismissedQuestions,
  })
  const [dismissError, setDismissError] = useState<{
    sessionId: string
    message: string
  } | null>(null)
  const { dismissAsk, settleAsk } = backend
  // Clear a stale question: the harness closes it as dismissed and tells
  // only an agent that waits for it; a card with no ask entry gets
  // a settlement only. Either way every client shows the card dismissed.
  const dismissQuestion = useCallback(
    async (question: AwaitingQuestion) => {
      if (!dismissAsk) return
      const sessionId = conversation.id
      const mark = (add: boolean) =>
        setDismissing((current) => {
          const ids = new Set(
            current.sessionId === sessionId ? current.ids : [],
          )
          if (add) ids.add(question.questionId)
          else ids.delete(question.questionId)
          return { sessionId, ids }
        })
      mark(true)
      setDismissError(null)
      try {
        if ((await dismissAsk(sessionId, question.questionId)) === 'no-entry') {
          if (!settleAsk) throw new Error('no settlement store')
          await settleAsk(
            sessionId,
            question.questionId,
            'dismissed',
            question.turnId,
          )
        }
      } catch {
        mark(false)
        setDismissError({
          sessionId,
          message: 'Could not dismiss the question. Try again from its card.',
        })
      }
    },
    [dismissAsk, settleAsk, conversation.id],
  )
  // Which of them the list has scrolled out of view, and its jumps: the
  // notice in the composer's tray shows while any is hidden.
  const [offscreenQuestions, setOffscreenQuestions] = useState<{
    offscreen: OffscreenQuestions
    jumps: QuestionJumps
  } | null>(null)
  const handleQuestionsOffscreen = useCallback(
    (offscreen: OffscreenQuestions, jumps: QuestionJumps) =>
      setOffscreenQuestions(offscreen.count > 0 ? { offscreen, jumps } : null),
    [],
  )

  // Pre-content phase text for the waiting indicator. Only trusted while the transcript
  // still ends at the user's message — on the real backend content arrives via
  // session events (not stream events), so once anything streamed the phase is
  // stale and mid-turn gaps fall back to the model line instead.
  const phaseDetail = (() => {
    if (!turnPhase) return null
    const last = conversation.messages[conversation.messages.length - 1] ?? null
    if (last && last.role !== 'user') return null
    switch (turnPhase) {
      case 'sending':
        return 'sending'
      case 'accepted':
        return 'queued, waiting to start'
      case 'merged':
        return 'added to the running turn'
      case 'started':
        return null
    }
  })()
  const waitingModelLabel = (() => {
    if (!effectiveModel) return 'model'
    const catalogLabel = modelOptions.find(
      (option) => option.id === effectiveModel,
    )?.label
    return formatModelLabel(
      catalogLabel ?? effectiveModel.split('::').at(-1) ?? effectiveModel,
    )
  })()
  const waitingFallback = turnVisualState.betweenSteps
    ? `continuing with ${waitingModelLabel}`
    : `waiting for ${waitingModelLabel}`

  /* Trace → message landing: a pending turn-focus for THIS session resolves
 to the transcript row to center (see lib/turn-anchor), recomputed as the
 transcript hydrates. Consumed when MessageList lands on it. A missing
 anchor drops the request only when nothing can still produce it — the
 transcript is hydrated AND no turn is running (a live turn writes its
 durable rows as it goes, so the click means "land there once it
 exists") — and only after a grace, because completion flips the status
 idle before the turn's last rows reach the transcript. So a stale
 request still can't fire on a later visit. */
  const chatFocusEvent = useChatMessageFocus()
  const chatFocus =
    chatFocusEvent && chatFocusEvent.sessionId === conversation.id
      ? chatFocusEvent
      : undefined
  const focusMessageId = useMemo(
    () =>
      !chatFocus
        ? null
        : chatFocus.entryId
          ? entryAnchorMessageId(
              conversation.messages,
              chatFocus.entryId,
              chatFocus.text,
            )
          : turnAnchorMessageId(
              withoutRepeatedStops(conversation.messages),
              chatFocus.turnId,
            ),
    [chatFocus, conversation.messages],
  )
  /* The transcript is paged: the turn may be above the loaded window. When
 no loaded row belongs to it and older history exists, ask for the pages
 back to the turn's first entry (the server widens the page to that
 block; no client cap), then let the landing below run on the result.
 One attempt per request — a turn that never wrote that entry is a miss,
 not a reason to keep paging — and the drop grace is held meanwhile. */
  const loadingOlderHistory = conversation.history?.loadingOlder === true
  const historyFetchedForFocusRef = useRef<number | null>(null)
  useEffect(() => {
    if (!chatFocus || focusMessageId !== null || !conversationsCtx) return
    if (conversation.hydrated === false || loadingOlderHistory) return
    if (conversation.history?.hasMore !== true) return
    if (historyFetchedForFocusRef.current === chatFocus.id) return
    historyFetchedForFocusRef.current = chatFocus.id
    void conversationsCtx.loadOlderMessages(conversation.id, {
      untilEntryId: chatFocus.entryId ?? turnFirstEntryId(chatFocus.turnId),
    })
  }, [
    chatFocus,
    focusMessageId,
    conversationsCtx,
    conversation.id,
    conversation.hydrated,
    conversation.history?.hasMore,
    loadingOlderHistory,
  ])
  const historyError = conversation.history?.error
  const [messageMissing, setMessageMissing] = useState(false)
  useEffect(() => {
    if (!chatFocus) return
    setMessageMissing(false)
    if (
      !shouldDropChatFocus({
        hydrated: conversation.hydrated,
        working: conversation.status === 'working',
        anchored: focusMessageId !== null,
        loadingHistory: loadingOlderHistory,
      })
    ) {
      return
    }
    // Any dep change — anchor resolved, a turn (re)started, a new request —
    // cancels the pending drop; the id guard in clearChatMessageFocus keeps
    // a stale timer from ever dropping a newer request.
    const timer = window.setTimeout(() => {
      clearChatMessageFocus(chatFocus.id)
      // A failed read says so in the list; a reload tries the address again.
      if (!chatFocus.entryId || historyError) return
      leaveMessageAddress(chatFocus.sessionId, chatFocus.entryId)
      setMessageMissing(true)
    }, CHAT_FOCUS_DROP_GRACE_MS)
    return () => window.clearTimeout(timer)
  }, [
    chatFocus,
    conversation.hydrated,
    conversation.status,
    focusMessageId,
    loadingOlderHistory,
    historyError,
  ])
  const chatFocusRef = useRef(chatFocus)
  chatFocusRef.current = chatFocus

  /* "Show in transcript" from a background item's view (acp-agents §3.3):
     its call, on a loaded page or one above, or a sub-agent's transcript. */
  const loadOlderForBackground = useMemo(() => {
    const load = conversationsCtx?.loadOlderMessages
    return load ? () => load(conversation.id) : undefined
  }, [conversationsCtx?.loadOlderMessages, conversation.id])
  const {
    show: showBackgroundCall,
    searching: searchingBackgroundCall,
    drop: dropBackgroundCall,
  } = useShowBackgroundCall({
    sessionId: conversation.id,
    messages: conversation.messages,
    hasMore: conversation.history?.hasMore === true,
    loadingOlder: loadingOlderHistory,
    historyError: conversation.history?.error,
    loadOlder: loadOlderForBackground,
    openConversation: conversationsCtx?.openConversationInPanel,
    focus: setQuoteFocusId,
  })

  /* "Show in conversation" from the context pane (chat-projects §1.3.6): a
     loaded row is landed on at once; an entry above the loaded window asks
     for the pages back to it (the older-pages read), once, then lands. */
  const [entryFocus, setEntryFocus] = useState<{
    entryId: string
    requested: boolean
  } | null>(null)
  const showInConversation = useCallback(
    (target: { entryId?: string; messageId?: string }) => {
      if (target.messageId) {
        setQuoteFocusId(target.messageId)
        return
      }
      if (target.entryId)
        setEntryFocus({ entryId: target.entryId, requested: false })
    },
    [],
  )
  useEffect(() => {
    if (!entryFocus) return
    const found = entryAnchorMessageId(
      conversation.messages,
      entryFocus.entryId,
    )
    if (found) {
      setQuoteFocusId(found)
      setEntryFocus(null)
      return
    }
    if (loadingOlderHistory) return
    if (
      entryFocus.requested ||
      !conversationsCtx ||
      conversation.history?.hasMore !== true
    ) {
      setEntryFocus(null)
      return
    }
    setEntryFocus({ ...entryFocus, requested: true })
    void conversationsCtx.loadOlderMessages(conversation.id, {
      untilEntryId: entryFocus.entryId,
    })
  }, [
    entryFocus,
    conversation.messages,
    conversation.id,
    conversation.history?.hasMore,
    loadingOlderHistory,
    conversationsCtx,
  ])

  const handleFocusMessageHandled = useCallback(() => {
    const focus = chatFocusRef.current
    if (!focus) return
    clearChatMessageFocus(focus.id)
    if (focus.entryId) leaveMessageAddress(focus.sessionId, focus.entryId)
  }, [])
  const dropJump = useCallback(() => {
    setEntryFocus(null)
    dropBackgroundCall()
    handleFocusMessageHandled()
  }, [dropBackgroundCall, handleFocusMessageHandled])
  // A jump still waiting for its page would take them away again.
  useEffect(() => {
    if (sentHere > 0) dropJump()
  }, [sentHere, dropJump])
  useDropJump(
    viewRef,
    entryFocus !== null ||
      searchingBackgroundCall ||
      (Boolean(chatFocus) && focusMessageId === null),
    dropJump,
  )

  const loadingPlace = useLoadReadingPlace({
    chat: conversation.id,
    messages: conversation.messages,
    hydrated: conversation.hydrated !== false,
    hasMore: conversation.history?.hasMore === true,
    outranked:
      sentHere > 0 ||
      Boolean(quoteFocusId ?? chatFocus) ||
      entryFocus !== null ||
      waitingQuestions.length > 0,
    loadBackTo: useMemo(() => {
      const load = conversationsCtx?.loadOlderMessages
      return load
        ? (untilEntryId: string) => load(conversation.id, { untilEntryId })
        : undefined
    }, [conversationsCtx?.loadOlderMessages, conversation.id]),
  })

  /* Paged history: the list asks for the page above when the reader nears
 the top, and for placeholder calls when a group expands. Both are
 store actions; the view only forwards them with its conversation id. */
  const loadOlderMessages = conversationsCtx?.loadOlderMessages
  const loadActivityEntries = conversationsCtx?.loadActivityEntries
  const handleLoadOlder = useMemo(
    () =>
      loadOlderMessages
        ? () => {
            void loadOlderMessages(conversation.id)
          }
        : undefined,
    [loadOlderMessages, conversation.id],
  )
  const handleLoadActivityEntries = useMemo(
    () =>
      loadActivityEntries
        ? (entryIds: string[], opts?: { closed?: boolean }) =>
            loadActivityEntries(conversation.id, entryIds, opts)
        : undefined,
    [loadActivityEntries, conversation.id],
  )

  const isDock = density === 'dock'
  const compact = isDock || onBack !== undefined
  const headerPad = compact ? 'px-3 @2xl:px-4' : 'px-3 @2xl:px-6 @5xl:px-9'
  // The list's own sides (`MessageList`): the composer lines up with it.
  const footerPad = side
    ? 'chat-footer-safe px-3 pb-3 pt-2 @2xl:px-4 @2xl:pb-4'
    : 'chat-footer-safe px-3 pb-3 pt-2 @2xl:px-12 @2xl:pb-4'

  // It speaks of the mode that shows, so not while none does.
  const permissionModePanel =
    approvalSettings.mode && approvalSettings.modeNotice ? (
      <PermissionModeNotice
        notice={approvalSettings.modeNotice}
        onDismiss={approvalSettings.dismissModeNotice}
      />
    ) : null

  // Model-switch progress belongs to the composer column, like every other
  // footer notice; outside it, the panel spanned the whole pane.
  const modelSwitchPanel =
    modelSwitch.error || modelSwitch.notice ? (
      <StatusPanel
        role={modelSwitch.error ? 'alert' : 'status'}
        variant={modelSwitch.error ? 'alert' : 'info'}
        className="mb-2"
        headline={
          modelSwitch.error ? 'Model switch not completed' : 'Switching models'
        }
        detail={modelSwitch.error ?? modelSwitch.notice}
      />
    ) : null
  const messageMissingPanel = messageMissing ? (
    <StatusPanel
      role="status"
      className="mb-2"
      headline="That message isn't in this chat"
      detail="It may belong to a version of the chat that was replaced."
      action={
        <Button
          variant="secondary"
          size="sm"
          onClick={() => setMessageMissing(false)}
        >
          Dismiss
        </Button>
      }
    />
  ) : null

  // Resolve the working directory to its managed worktree so landed /
  // land-blocked events can be scoped to this conversation.
  const [worktreeRefresh, setWorktreeRefresh] = useState(0)
  useEffect(() => onEngineReturned(() => setWorktreeRefresh((t) => t + 1)), [])
  const worktreeInfo = useWorktreeBinding(
    conversation.workingDir ?? null,
    worktreeEnabled && workingDirEnabled,
    worktreeRefresh,
  )
  const worktreeInfoRef = useRef<WorktreeInfo | null>(worktreeInfo)
  worktreeInfoRef.current = worktreeInfo

  // Only surface events for the worktree this conversation points at or
  // claimed through this console flow — never every land on the bus.
  const eventConcernsConversation = useCallback(
    (worktreeId: string) =>
      worktreeInfoRef.current?.worktree_id === worktreeId ||
      consoleClaimFor(conversation.id)?.worktreeId === worktreeId,
    [conversation.id],
  )

  const handleLanded = useCallback(
    (evt: WorktreeLandedEvent) => {
      if (!eventConcernsConversation(evt.worktree_id)) return
      const content = formatLandedNotice(evt)
      onAppendMessage(conversation.id, makeSystemNotice(content))
      announcer.announce(content)
      setWorktreeRefresh((t) => t + 1)
    },
    [conversation.id, eventConcernsConversation, onAppendMessage, announcer],
  )

  const handleLandBlocked = useCallback(
    (evt: WorktreeLandBlockedEvent) => {
      if (!eventConcernsConversation(evt.worktree_id)) return
      const content = formatLandBlockedNotice(evt)
      onAppendMessage(conversation.id, makeSystemNotice(content, 'warn'))
      announcer.announceAssertive(content)
      setWorktreeRefresh((t) => t + 1)
    },
    [conversation.id, eventConcernsConversation, onAppendMessage, announcer],
  )

  useWorktreeEvents({
    enabled: worktreeEnabled,
    onLanded: handleLanded,
    onLandBlocked: handleLandBlocked,
  })

  const pickedWorktreeRef = useRef<string | null>(null)
  // Re-scope the working directory. Allowed mid-conversation (no irreversible
  // lock); a change after the chat has started drops a visible marker so the
  // directory the agent operates in is never silently swapped.
  const handleWorkingDirChange = useCallback(
    (next: string, opts?: { remember?: boolean; keep?: boolean }) => {
      // While it starts, its worktree is made of the folder it had.
      if (readOnly || isChatStarting(conversation.id)) return
      const id = conversation.id
      const prev = conversation.workingDir ?? null
      // The next new chat has this folder marked, not "No project".
      if (conversation.draft) saveNewChatNoProject(false)
      setFolderProblem(null)
      // Also when it is the same one, made again in the picker.
      folderChoiceRef.current += 1
      workingDirActivationRef.current = null
      setWorkingDirResolving(false)
      missingDirRef.current = null
      setMissingDir(null)
      workingDirRef.current = next
      // A worktree picked for a new chat is where it works, not where one more
      // is made from.
      const keep = pickedWorktreeRef.current === next
      onUpdateWorkingDir(id, next, keep ? { keep, remember: false } : opts)
      // The editor follows the chat: picking a folder here repoints the
      // shared editor workspace so the editor page shows this project.
      void syncEditorWorkspace(next)
      if (!conversation.draft && next !== prev) {
        onAppendMessage(
          id,
          makeWorkingDirNotice({
            path: next,
            previousPath: prev,
            cause: 'selected',
          }),
        )
      }
    },
    [
      readOnly,
      conversation.id,
      conversation.workingDir,
      conversation.draft,
      onUpdateWorkingDir,
      onAppendMessage,
    ],
  )

  // The three ways on from a folder that is gone (`MissingFolderNotice`).
  // Each takes the notice with it, so the cursor goes to the message.
  const [choosingFolder, setChoosingFolder] = useState(false)
  const checkFolderAgain = useCallback(async () => {
    if (!missingDir) return
    if ((await reconcileWorkingDir(missingDir)) === undefined)
      announcer.announce("The folder still isn't there.")
    else requestComposerFocus(composerId)
  }, [missingDir, reconcileWorkingDir, announcer, composerId])
  const goOnInWorktree = useCallback(async () => {
    if (missingDir && (await bringWorktreeBack(missingDir)) !== undefined)
      requestComposerFocus(composerId)
  }, [missingDir, bringWorktreeBack, composerId])
  const folderStays = useCallback(
    (why: string) =>
      onAppendMessage(
        conversation.id,
        makeSystemNotice(`${why} The chat stays where it is.`, 'warn'),
      ),
    [conversation.id, onAppendMessage],
  )
  const goOnInFolder = useCallback(
    (path: string) => {
      // The list was open already when the turn began.
      if (turnRunningRef.current) {
        folderStays('a turn is running in this folder.')
        return
      }
      handleWorkingDirChange(path)
      requestComposerFocus(composerId)
    },
    [folderStays, handleWorkingDirChange, composerId],
  )
  const [leavingProject, setLeavingProject] = useState(false)
  const leavingProjectRef = useRef(false)
  const leaveProject = useCallback(async () => {
    const gone = conversation.workingDir
    const choice = folderChoiceRef.current
    const next = await fetchDefaultWorkingDir()
    // With no folder at all, the harness would go on in the missing one.
    if (!next) {
      folderStays('there is no default folder to go on in; choose one.')
      return
    }
    // What no longer needs the default folder: another one was picked, or the
    // same one again, or it is back.
    const settled = () =>
      workingDirRef.current !== gone || folderChoiceRef.current !== choice
        ? 'works in the folder that was chosen meanwhile'
        : missingDirRef.current !== gone
          ? 'keeps its folder: it is there again'
          : null
    if (settled()) return
    // The project first: when that fails, nothing has changed.
    if (
      chatCaps.projects &&
      !conversation.parentId &&
      conversation.projectId !== NO_PROJECT
    ) {
      setLeavingProject(true)
      try {
        await conversationsCtx?.moveToProject(conversation.id, NO_PROJECT)
      } catch (err) {
        folderStays(`the chat could not leave its project: ${errText(err)}.`)
        return
      } finally {
        setLeavingProject(false)
      }
      const stays =
        settled() ??
        (turnRunningRef.current
          ? 'keeps its folder: a turn is running there'
          : null)
      if (stays) {
        onAppendMessage(
          conversation.id,
          makeSystemNotice(
            `the chat has left its project, and ${stays}.`,
            'warn',
          ),
        )
        return
      }
    }
    goOnInFolder(next)
  }, [
    chatCaps.projects,
    conversation.id,
    conversation.parentId,
    conversation.projectId,
    conversation.workingDir,
    conversationsCtx,
    folderStays,
    goOnInFolder,
    onAppendMessage,
  ])
  const goOnWithoutProject = useCallback(async () => {
    // Pressed twice, the second one would find the project gone already.
    if (leavingProjectRef.current) return
    leavingProjectRef.current = true
    try {
      await leaveProject()
    } finally {
      leavingProjectRef.current = false
    }
  }, [leaveProject])
  const retryFailedTurn = useCallback(async () => {
    if (
      conversation.workingDir &&
      (await folderForSend(conversation.workingDir)) === undefined
    )
      throw new Error(
        "the turn did not start: this chat's folder isn't there any more",
      )
    await modeIsSet()
    await retryTurn(conversation.id, goal !== null)
  }, [conversation.id, conversation.workingDir, folderForSend, goal, modeIsSet])

  // "No project" in a new chat's folder picker: the chat starts unscoped,
  // and the next new chat that asks has it marked. A chat that has started
  // keeps its folder controls as they are.
  const chooseNoProject = conversationsCtx?.chooseNoProject
  const moveToProject = conversationsCtx?.moveToProject
  const workingDirNoProject = useMemo(
    () =>
      conversation.draft && !readOnly && chooseNoProject
        ? {
            selected: conversation.noProject === true,
            onSelect: () => {
              saveNewChatNoProject(true)
              // A project it was put in by name holds without its folder too.
              if (
                conversation.projectId !== undefined &&
                conversation.projectId !== NO_PROJECT
              )
                void moveToProject?.(conversation.id, NO_PROJECT).catch(
                  () => undefined,
                )
              chooseNoProject(conversation.id)
            },
          }
        : undefined,
    [
      conversation.draft,
      conversation.noProject,
      conversation.id,
      conversation.projectId,
      readOnly,
      chooseNoProject,
      moveToProject,
    ],
  )

  const folderLocked = streamingIndicator || harnessBlocked
  const projectControls = composerControls?.project.length
    ? composerControls.project
    : undefined
  const transcriptLoadFailed = Boolean(
    conversationsCtx?.conversationLoadErrors?.[conversation.id],
  )
  // The one place to choose the folder, while the chat is new. Afterwards the
  // Context pane says which it is.
  const folderRow = shouldShowFolderRow({
    chat: conversation,
    awaitingSetup: importedAwaitingSetup,
    undecided:
      sending ||
      streamingIndicator ||
      sessionHydrating ||
      checkingImportedTurn ||
      transcriptLoadFailed,
    folderProblem: folderError !== null,
    folderMissing,
  })
  const hiddenSections = useHiddenSections()
  const folderInPane =
    asideEnabled &&
    !hiddenSections.has('project') &&
    !hiddenSections.has('project:branch')
  // The palette's "Change folder" and "Change branch".
  const offersFolder = workingDirEnabled && !side && folderRow
  const offersBranch =
    workingDirEnabled &&
    !side &&
    conversationWorkingDir !== null &&
    !folderMissing &&
    !!projectControls &&
    (folderRow || folderInPane)
  const folderButton =
    !sessionHydrating &&
    !checkingImportedTurn &&
    !folderMissing &&
    (!folderInPane || !asideVisible || sideChatVisible)
  // Profiles and kits hold only on iii (D2): a harness without them has no
  // profile picker.
  const offersAgent =
    conversationsCtx !== null && !side && harnessControls.profiles
  const offersMemory =
    !side && realBackend && (conversationsCtx?.memoryAvailable ?? false)
  // The new composer alone has "Chat options". On a desktop they list the
  // agent, the memory and a folder in sight nowhere else; a phone's sheet always
  // has something.
  const offersOptions =
    composerChoice === 'rich' &&
    !side &&
    (phoneViewport ||
      offersAgent ||
      offersMemory ||
      (workingDirEnabled && !folderRow && folderButton))
  const [folderRequest, setFolderRequest] = useState<FolderRequest>()
  const askFolder = useCallback(
    (part: FolderRequest['part']) => {
      if (folderRow) {
        setFolderRequest((current) => ({ seq: (current?.seq ?? 0) + 1, part }))
        return
      }
      setAsideRequest((current) => ({
        seq: (current?.seq ?? 0) + 1,
        tab: 'context',
        section: 'project',
        branch: true,
      }))
    },
    [folderRow],
  )

  const canMoveFolder = canChangeProjectFolder(conversation, harnessCatalog)
  useEffect(
    () =>
      onWorkingDirectoryChangeRequest(({ sessionId, path, from }) => {
        if (!workingDirEnabled || sessionId !== conversation.id) return false
        // Asked by a move or its undo: a turn may have started since.
        if (
          from &&
          (!canMoveFolder ||
            turnRunningRef.current ||
            isChatStarting(sessionId) ||
            workingDirRef.current !== from)
        )
          return false
        handleWorkingDirChange(path)
        return true
      }),
    [conversation.id, handleWorkingDirChange, workingDirEnabled, canMoveFolder],
  )

  /* Same shape as the working-directory request above: the page asks, the
 view that owns the session decides. `handleThinkingLevelChange` is the
 one the picker calls, so a page and the picker leave the conversation in
 the same state. */
  useEffect(
    () =>
      onThinkingLevelChangeRequest(({ sessionId, level }) => {
        // An agent profile that pins the model disables the whole
        // model-and-reasoning panel, effort included, so a page must not
        // reach past a control the operator cannot use.
        if (sessionId !== conversation.id || modelLocked) return false
        handleThinkingLevelChange(level)
        return true
      }),
    [conversation.id, handleThinkingLevelChange, modelLocked],
  )

  // Picking a worktree claims it for this session; the working dir itself
  // arrives through the picker's shell-validated selection flow
  // (onWorkingDirChange with the worker-echoed canonical path), like every
  // other selection. Release any previous console claim first — the
  // registry holds one claim per session, so it must be released before it
  // is overwritten. The claim RPC is best-effort: a takeover failure (W210)
  // surfaces as a notice while the dir change still applies.
  const handlePickWorktree = useCallback(
    (wt: WorktreeInfo) => {
      const id = conversation.id
      pickedWorktreeRef.current = wt.path
      void (async () => {
        // Strict release -> record -> claim: overwriting the local record
        // before the release settles would make the release read the NEW
        // claim (keepPath matches) and leak the previous one server-side.
        await releaseConsoleClaimIfAny(id, { keepPath: wt.path })
        recordConsoleClaim(id, { worktreeId: wt.worktree_id, path: wt.path })
        try {
          await claimWorktree(wt.worktree_id, id)
        } catch (err) {
          onAppendMessage(
            id,
            makeSystemNotice(
              `could not claim worktree ${wt.branch} — ${errText(err)}`,
              'warn',
            ),
          )
        }
        setWorktreeRefresh((t) => t + 1)
      })()
    },
    [conversation.id, onAppendMessage],
  )

  // Chat's keyboard, through the same contract a worker page uses, so the
  // palette lists these rows under "Chat" with their keys.
  useQuoteHighlights(viewRef, heldQuotes, conversation.messages)
  const agentProfileName = conversation.agentProfile?.name
  const messageBlockRenderers = useExtMessageBlockRenderers()
  // Keyed on the quotes themselves: the chat's object is a new one with every
  // word of an answer, and what a message says would be read anew.
  const sideQuotesKey = JSON.stringify(side?.quotes ?? [])
  const sideQuotes = useMemo(
    () => JSON.parse(sideQuotesKey) as SideChatQuote[],
    [sideQuotesKey],
  )
  const summarizes = onBringBack !== undefined
  const wordsOf = useCallback(
    (message: Message): string | null => {
      if (message.role === 'assistant') return message.content
      if (message.role !== 'user') return null
      // A worker's rows show what they say in their own way.
      if (
        message.notification ||
        message.reaction ||
        message.spawn ||
        message.validation
      )
        return null
      // Shown as "Asked for a summary".
      if (summarizes && isSummaryPrompt(message.content)) return null
      const quoted = splitQuotedMessage(message.content, sideQuotes)
      return splitMessageBlocks(
        quoted?.rest ?? message.content,
        messageBlockRenderers,
      ).prose
    },
    [messageBlockRenderers, sideQuotes, summarizes],
  )
  const returnFromFindRef = useRef<ReturnFromFind>(null)
  const find = useChatFind({
    sessionId: conversation.id,
    messages: shownMessages,
    wordsOf,
    history:
      conversation.hydrated === false
        ? OPENING
        : ((side ? undefined : conversation.history) ?? NO_HISTORY),
    loadBackTo: useMemo(() => {
      const load = conversationsCtx?.loadOlderMessages
      return load
        ? (untilEntryId: string) => load(conversation.id, { untilEntryId })
        : undefined
    }, [conversationsCtx?.loadOlderMessages, conversation.id]),
    inView: () => entriesInView(viewRef.current),
  })
  const showFind = find.show
  const showFindAt = find.showAt
  const showFindRef = useRef(showFind)
  const showFindAtRef = useRef(showFindAt)
  useEffect(() => {
    showFindRef.current = showFind
    showFindAtRef.current = showFindAt
  })
  // A hit of the palette's search opens this chat at its message.
  useEffect(() => {
    let timer: number | undefined
    const take = () => {
      if (!hasFindRequest(conversation.id)) return
      const view = viewRef.current
      // The same chat in a pane behind another tab leaves it to the one shown,
      // or to itself once it is.
      if (!view || view.closest('[inert]') || !isShown(view)) {
        timer = window.setTimeout(take, 100)
        return
      }
      const hit = takeFindRequest(conversation.id)
      if (hit) showFindAtRef.current(hit)
    }
    const soon = () => {
      window.clearTimeout(timer)
      // Behind the palette's closing, which gives the focus back.
      timer = window.setTimeout(take)
    }
    soon()
    const stop = onFindRequest(soon)
    return () => {
      stop()
      window.clearTimeout(timer)
    }
  }, [conversation.id])
  // The pane's commands are the main chat's: a side chat listens by itself.
  useEffect(() => {
    const view = viewRef.current
    if (!inSideChat || !view) return
    const onKeyDown = (event: KeyboardEvent) => {
      if (
        event.defaultPrevented ||
        event.repeat ||
        !bindingMatchesEvent('Mod+F', event) ||
        (event.target as Element).closest('[data-chat-find]')
      )
        return
      event.preventDefault()
      showFindRef.current()
    }
    view.addEventListener('keydown', onKeyDown)
    return () => view.removeEventListener('keydown', onKeyDown)
  }, [inSideChat])
  const readSelection = useCallback(() => {
    const picked = selectionQuote(
      viewRef.current,
      messagesRef.current,
      agentProfileName,
    )
    const list = viewRef.current?.querySelector('[data-message-list]')
    return picked && list
      ? { ...picked, bounds: list.getBoundingClientRect() }
      : null
  }, [agentProfileName])
  const working = conversation.status === 'working'
  const conversationRef = useRef(conversation)
  conversationRef.current = conversation
  useEffect(() => {
    if (!commands) return
    const hasMessages = () => messagesRef.current.length > 0
    const messageNodes = () =>
      Array.from(
        viewRef.current?.querySelectorAll<HTMLElement>('[data-message-row]') ??
          [],
      )
    const focusedRow = () =>
      messageNodes().find((node) => node.contains(document.activeElement))
    const actOnFocused = (action: string) => {
      const row = focusedRow()
      const button = row?.querySelector<HTMLButtonElement>(
        `[data-message-action="${action}"]`,
      )
      if (button && !button.disabled) button.click()
    }
    const pendingApproval = () => {
      const view = viewRef.current
      return (
        view !== null && view.querySelector('[data-approval-actions]') !== null
      )
    }
    const waitingCalls = () =>
      Array.from(
        viewRef.current?.querySelectorAll('[data-approval-actions]') ?? [],
      )
    const answerApproval = (action: 'approve' | 'deny' | 'always-allow') => {
      const row = focusedRow()
      const waiting = waitingCalls()
      // The focused row if it is waiting; else the only waiting call. Two
      // waiting calls and no focus is a choice the keyboard must not make.
      const scope = row?.querySelector('[data-approval-actions]')
        ? row
        : waiting.length === 1
          ? waiting[0]
          : null
      scope
        ?.querySelector<HTMLButtonElement>(`[data-message-action="${action}"]`)
        ?.click()
    }
    return commands.register([
      {
        id: 'focus-composer',
        title: 'Focus message box',
        enabled: () => !readOnly,
        detail: 'Start typing a message',
        keywords: ['type', 'write', 'input', 'message', 'composer'],
        run: () => requestComposerFocus(composerId),
      },
      {
        id: 'find',
        title: 'Find in chat',
        detail: 'Search your messages and the replies',
        keywords: ['search', 'text', 'word', 'look'],
        shortcut: 'Mod+F',
        firesWhileTyping: true,
        // Pressed again in the bar, the key is the browser's own search. A
        // dialog keeps it, and a side chat has a bar of its own.
        enabled: () => {
          const focused = document.activeElement
          const chat = focused?.closest('[data-chat-session-id]')
          return (
            !focused?.closest(
              '[data-chat-find], [role="dialog"], [role="alertdialog"]',
            ) &&
            (!chat || chat === viewRef.current)
          )
        },
        run: () => showFindRef.current(),
      },
      {
        id: 'next-message',
        title: 'Next message',
        detail: 'Move focus to the next message',
        keywords: ['down', 'read', 'inspect'],
        run: () => stepRef.current?.(1),
      },
      {
        id: 'previous-message',
        title: 'Previous message',
        detail: 'Move focus to the previous message',
        keywords: ['up', 'read', 'inspect'],
        run: () => stepRef.current?.(-1),
      },
      // A long chat is read turn by turn. While typing too: the message box
      // has the keyboard most of the time.
      {
        id: 'previous-turn',
        title: 'Previous turn',
        detail: 'Go to the turn before the one in view',
        keywords: ['up', 'read', 'question', 'jump'],
        shortcut: 'Alt+PageUp',
        firesWhileTyping: true,
        // A side chat has no line map to go by.
        enabled: () => turnStepRef.current !== null,
        run: () => turnStepRef.current?.(-1),
      },
      {
        id: 'next-turn',
        title: 'Next turn',
        detail: 'Go to the turn after the one in view',
        keywords: ['down', 'read', 'question', 'jump'],
        shortcut: 'Alt+PageDown',
        firesWhileTyping: true,
        enabled: () => turnStepRef.current !== null,
        run: () => turnStepRef.current?.(1),
      },
      {
        id: 'latest',
        title: 'Scroll to end',
        detail: 'Jump to the latest message of the conversation',
        keywords: ['bottom', 'latest', 'scroll', 'tail'],
        shortcut: 'End',
        run: () => {
          const list = viewRef.current?.querySelector<HTMLElement>(
            '[data-message-list]',
          )
          list?.scrollTo({ top: list.scrollHeight })
        },
      },
      {
        id: 'approve',
        title: 'Approve function call',
        detail: 'Let the waiting function call run',
        keywords: ['allow', 'yes', 'permission'],
        enabled: pendingApproval,
        run: () => answerApproval('approve'),
      },
      {
        id: 'deny',
        title: 'Deny function call',
        detail: 'Stop the waiting function call from running',
        keywords: ['reject', 'no', 'permission'],
        enabled: pendingApproval,
        run: () => answerApproval('deny'),
      },
      {
        id: 'always-allow',
        title: 'Always allow this function',
        detail: 'Approve it now and stop asking',
        keywords: ['allow', 'permission', 'session', 'trust'],
        // Not every waiting call offers it, and with several of them the
        // palette cannot tell which one is meant.
        enabled: () => {
          const [call, ...others] = waitingCalls()
          return (
            others.length === 0 &&
            Boolean(call?.querySelector('[data-message-action="always-allow"]'))
          )
        },
        run: () => answerApproval('always-allow'),
      },
      {
        id: 'expand',
        title: 'Expand or collapse message',
        detail: 'Open or fold the focused function call',
        keywords: ['open', 'fold', 'details'],
        run: () => actOnFocused('toggle'),
      },
      {
        id: 'copy',
        title: 'Copy message',
        detail: 'Copy the focused message to the clipboard',
        keywords: ['clipboard'],
        run: () => actOnFocused('copy'),
      },
      {
        id: 'copy-chat',
        title: 'Copy whole chat',
        detail: 'Copy every message as Markdown',
        keywords: ['clipboard', 'export', 'transcript', 'conversation'],
        enabled: hasMessages,
        run: () => void exportChat('copy', conversationRef.current),
      },
      {
        id: 'download-chat',
        title: 'Download chat',
        detail: 'Save every message as a Markdown file',
        keywords: ['export', 'save', 'file', 'transcript', 'conversation'],
        enabled: hasMessages,
        run: () => void exportChat('download', conversationRef.current),
      },
      {
        id: 'model',
        title: 'Change model',
        enabled: () => !readOnly,
        detail: 'Pick the model for this chat',
        keywords: ['provider', 'picker', 'llm', 'switch'],
        run: handleOpenModelPicker,
      },
      ...(offersOptions
        ? [
            {
              id: 'options',
              title: 'Chat options',
              enabled: () => !readOnly,
              detail: "This chat's agent, memory and other choices",
              keywords: ['settings', 'agent', 'memory', 'permissions', 'menu'],
              run: () => setChatOptionsRequest((n = 0) => n + 1),
            },
          ]
        : []),
      ...(offersFolder
        ? [
            {
              id: 'folder',
              title: 'Change folder',
              enabled: () => !folderLocked,
              detail: 'Pick the folder this chat works in',
              keywords: ['directory', 'project', 'worktree', 'switch', 'cwd'],
              run: () => askFolder('folder'),
            },
          ]
        : []),
      ...(offersBranch
        ? [
            {
              id: 'branch',
              title: 'Change branch',
              enabled: () => !folderLocked,
              detail: "Pick the branch of this chat's folder",
              keywords: ['git', 'worktree', 'checkout', 'switch'],
              run: () => askFolder('branch'),
            },
          ]
        : []),
      {
        id: 'stop',
        title: 'Stop generating',
        detail: 'Interrupt the running response',
        keywords: ['cancel', 'interrupt', 'abort'],
        shortcut: 'Escape',
        firesWhileTyping: true,
        enabled: () => working || streamingIndicator || chatStarting,
        run: handleStop,
      },
      ...(asideEnabled
        ? [
            {
              id: 'show-context',
              title: 'Show context pane',
              detail: 'Agents, pull requests, links, files and images',
              keywords: [
                'side panel',
                'branch',
                'changes',
                'agents',
                'subagents',
              ],
              // ⌘⌥0 on a Mac, Ctrl+Alt+0 elsewhere (§1.3.6).
              shortcut: CONTEXT_PANE_SHORTCUT,
              firesWhileTyping: true,
              enabled: () => !asideVisible,
              run: () => showAside('context'),
            },
            {
              id: 'hide-context',
              title: 'Hide context pane',
              detail: 'Close the context pane',
              keywords: ['side panel', 'close'],
              shortcut: CONTEXT_PANE_SHORTCUT,
              firesWhileTyping: true,
              enabled: () => asideVisible,
              run: hideAside,
            },
            {
              id: 'ask-in-side-chat',
              title: 'Ask in side chat',
              detail: 'Ask a quick question without leaving this chat',
              keywords: ['side panel', 'question', 'quote', 'btw'],
              run: () => {
                const picked = selectionQuote(
                  viewRef.current,
                  messagesRef.current,
                  conversation.agentProfile?.name,
                )
                if (picked) askInSideChat(picked.quote)
                else showAside('side-chat')
              },
            },
          ]
        : []),
    ])
  }, [
    commands,
    composerId,
    handleOpenModelPicker,
    offersOptions,
    offersFolder,
    offersBranch,
    folderLocked,
    askFolder,
    handleStop,
    working,
    streamingIndicator,
    chatStarting,
    readOnly,
    asideEnabled,
    asideVisible,
    hideAside,
    showAside,
    askInSideChat,
    conversation.agentProfile?.name,
  ])

  useOpenInEditorCommand(commands, conversationWorkingDir)
  const worktreePicker = worktreeEnabled
    ? { enabled: true, onPick: handlePickWorktree }
    : undefined
  // Nothing was chosen, so nothing is changed: the one time it still can be.
  const mayGetFolder =
    conversationWorkingDir === null &&
    (conversation.started === true || conversation.messages.length > 0) &&
    !conversation.parentId &&
    !sessionHydrating &&
    !checkingImportedTurn &&
    !folderRow &&
    !readOnly
  const folderChoice: ChatFolderChoice | undefined = workingDirEnabled
    ? {
        picker: mayGetFolder
          ? {
              value: null,
              onChange: handleWorkingDirChange,
              defaultDir: defaultWorkingDir,
              disabled: folderLocked,
            }
          : undefined,
        controls: projectControls,
      }
    : undefined

  const conversationBodyRef = useRef<HTMLDivElement>(null)
  // The welcome is for a chat that has nothing in it yet: a draft, or a
  // session the person opened that never started. A sub-agent's session
  // is never that, and neither is one whose transcript failed to load
  // (a read that times out leaves it "hydrated" and empty): both would
  // otherwise read as a blank new chat, inviting a message into a session
  // that is someone else's work.
  const freshChat =
    conversation.draft === true ||
    (conversation.started !== true &&
      !conversation.parentId &&
      !conversation.spawnedBy)
  // A chat bound to a session from its agent's own list (`ade::conversations::attach`): the agent holds the earlier messages.
  const continuedEmpty =
    !side &&
    imported &&
    conversation.sessionMetadata?.external_source === conversation.harness &&
    shownMessages.length === 0 &&
    conversation.hydrated !== false &&
    !transcriptLoadFailed &&
    !isThinking &&
    // The line stands in for the welcome only: a missing, stopped or failing harness keeps its recovery screen.
    resolveEmptyState(
      conversationsCtx,
      density,
      undefined,
      undefined,
      ownModelList,
    ).variant === 'ready'
  const continuedName = harnessEntry(
    harnessCatalog,
    conversation.harness ?? '',
  ).name
  const continuedLine = (
    <p
      data-continued-session
      className="flex items-start gap-2 font-inter text-body leading-5 text-ink-faint"
    >
      <Info className="mt-0.5 size-4 shrink-0" aria-hidden />
      {`This chat continues “${conversation.title}” in ${continuedName}. ${continuedName} remembers the earlier messages; they are not shown here.`}
    </p>
  )
  const welcome =
    !side &&
    !continuedEmpty &&
    !readOnly &&
    freshChat &&
    !transcriptLoadFailed &&
    shownMessages.length === 0 &&
    !isThinking &&
    !streamingIndicator &&
    conversation.hydrated !== false &&
    !harnessBlocked &&
    // While the harness probe or the first catalog read is in flight the
    // welcome holds, as the empty state's "ready" hero does: deciding only
    // once the models arrive docked the composer at the foot first, then
    // threw it 370px up to the centre under the pointer.
    (!conversationsCtx ||
      modelOptions.length > 0 ||
      catalogLoading ||
      !harnessControls.model)
  // The profile, and a draft's harness, are fixed once the conversation has a
  // message (D5); a started chat's harness moves only through harness::switch.
  const selectionLocked =
    streamingIndicator ||
    chatStarting ||
    harnessBlocked ||
    (!importedAwaitingSetup &&
      (sessionHydrating ||
        conversation.started === true ||
        (conversation.draft === true
          ? !nothingSaid(conversation)
          : conversation.messages.length > 0)))
  const draftHarness = conversation.draft === true
  // A chat that has started stays where it is, and so does a side chat.
  const runOn =
    conversation.draft && !side && backend.id === 'real' && conversationsCtx ? (
      <RunOnPicker
        disabled={readOnly || streamingIndicator || chatStarting}
        carry={() =>
          carryChat(
            () => {
              const text = conversationsCtx.getDraftText(conversation.id) ?? ''
              return {
                text,
                title: conversation.titleManual
                  ? conversation.title
                  : deriveTitle(text),
                titleManual: conversation.titleManual,
                attachments:
                  conversationsCtx.getDraftAttachments(conversation.id) ?? [],
                harness: harnessId,
                // What only this engine knows stays: folder, agent, memory.
                metadata: metadataFor({
                  model: conversation.model,
                  thinkingLevel: conversation.thinkingLevel,
                  speed: conversation.speed,
                }),
              }
            },
            (text) => conversationsCtx.letGoOfDraft(conversation.id, text),
          )
        }
      />
    ) : undefined
  const harnessChoice: HarnessChoice | undefined =
    harnessUi && conversationsCtx
      ? {
          entries: harnessCatalog.harnesses,
          reasonFor: (entry) => {
            if (!harnessPickable(entry))
              return (
                entry.detail || harnessStateLabel(entry, harnessCatalog.default)
              )
            if (readOnly || harnessSwitch.pending)
              return 'This chat can’t switch now'
            if (draftHarness)
              return selectionLocked ? 'Fixed for this chat' : null
            // Idle reads isStreaming and serverWorking, not streamingIndicator,
            // which turns false at Stop while the harness still runs the turn.
            return harnessSwitchBlock(
              harnessCatalog,
              {
                harness: conversation.harness,
                legacyHarness: conversation.legacyHarness,
                parentId: conversation.parentId,
                idle: !isStreaming && !serverWorking,
              },
              entry,
            )
          },
          note: draftHarness
            ? null
            : 'A model of another harness continues this chat there. You are asked first.',
          onPick: (entry, model, effort) => {
            if (!draftHarness) {
              void harnessSwitch.request(entry, { model, effort })
              return { asks: true }
            }
            conversationsCtx.setHarness(
              conversation.id,
              entry.id,
              // iii starts where a new chat does; another harness's list is
              // read once it is picked, and names its own starting model.
              model ??
                (entry.id === DEFAULT_HARNESS_ID
                  ? conversationsCtx.newChatModel()
                  : null),
              true,
            )
            applyHarnessPick({ model, effort })
            return { asks: false }
          },
          onOpen: () => void refreshHarnessCatalog(),
        }
      : undefined
  // A started chat keeps its profile (its instructions are already in the
  // session's context, and swapping in place would not take them out).
  // Picking another one offers a new chat with it instead, which is sent a
  // summary of this one as its first message (lib/chat-handoff).
  const canHandoff =
    !!onStartNewChat &&
    !readOnly &&
    !streamingIndicator &&
    !harnessBlocked &&
    !sessionHydrating &&
    (conversation.started === true || conversation.messages.length > 0)
  // Right after `/clear` there is nothing to hand over: the new chat is empty.
  const startsEmpty =
    conversation.messages.some((m) => m.role === 'system' && m.cleared) &&
    !saidSinceFresh(conversation.messages)
  const startHandoff = useStableCallback(async () => {
    const profile = handoffProfile
    if (!profile || !onStartNewChat) return
    const summary = startsEmpty
      ? null
      : await summarizeForHandoff(await getIiiClient(), {
          sessionId: conversation.id,
          model: conversation.model ?? null,
          messages: conversation.messages,
        })
    onStartNewChat({
      // Sent as the new chat's first message once it can send; it names
      // this chat so the new agent can read it when the summary falls short.
      text:
        summary === null
          ? ''
          : handoffMessage(summary, {
              title: conversation.title,
              sessionId: conversation.id,
            }),
      // It carries on this chat's work, under this chat's name.
      ...(summary === null ? {} : { title: conversation.title }),
      // The profile brings its own model and effort; without them the new
      // chat keeps this one's.
      model: profile.model ?? conversation.model ?? null,
      thinkingLevel: profile.reasoningEffort ?? thinkingLevel,
      workingDir: conversation.workingDir ?? null,
      ...(!conversation.workingDir || conversation.projectId === NO_PROJECT
        ? { noProject: true }
        : {}),
      ...(conversation.workingDir ? { keepFolder: true } : {}),
      projectId: conversation.projectId,
      agentProfile: profile,
      systemPrompt: DEFAULT_SYSTEM_PROMPT_STATE,
      attachments: [],
    })
  })
  const closeHandoff = useCallback((open: boolean) => {
    if (!open) setHandoffProfile(null)
  }, [])
  const requestModel = useStableCallback(modelSwitch.request)
  const changeMemoryBank = useStableCallback((next: string | null) =>
    conversationsCtx?.setMemoryBank(conversation.id, next),
  )
  const openAnother = (more: Parameters<typeof chatInFolderOf>[1]) =>
    onOpenNewChat?.(chatInFolderOf(conversation, more))
  const canOpenAnother = Boolean(onOpenNewChat && conversation.workingDir)
  const newChatHere = canOpenAnother
    ? () => openAnother({ text: '', keepFolder: true })
    : undefined
  // With a task that switches branches it needs a worktree. A harness without
  // them has no such setting.
  const newChatWith =
    canOpenAnother && chatSettings.worktrees
      ? (text: string) => openAnother({ text, ownWorktree: true })
      : undefined
  const handoffDialog = (
    <ConfirmDialog
      open={handoffProfile !== null}
      onOpenChange={closeHandoff}
      title="Start a new chat?"
      description={
        startsEmpty
          ? "An agent can't change mid-chat. The new chat starts with the agent you picked."
          : "An agent can't change mid-chat. The new chat starts with the agent you picked and sends it a summary of this one right away."
      }
      confirmLabel="Start new chat"
      busyLabel="Writing summary"
      cancelLabel="Keep this chat"
      onConfirm={startHandoff}
    />
  )
  const agentPicker = offersAgent
    ? made(
        agentPickerFor,
        conversation.id,
        {
          systemPrompt: effectiveSystemPrompt,
          onSystemPromptChange: bound(
            conversationsCtx.setSystemPrompt,
            conversation.id,
          ),
          agentProfile: conversation.agentProfile,
          onAgentProfileChange: bound(
            conversationsCtx.setAgentProfile,
            conversation.id,
          ),
          preselectDefaultAgent: startsHere && !harnessBlocked,
          selectionLocked,
          onPickInNewChat: canHandoff ? setHandoffProfile : undefined,
        },
        handoffDialog,
        composerControls?.agent,
      )
    : undefined

  const chatTitle = useStableCallback(
    (id: string) => listedConversations?.find((c) => c.id === id)?.title,
  )
  const readPrompts = useCallback(
    () => sentPrompts(messagesRef.current, imported),
    [imported],
  )
  const refreshAgent = agentOptions?.refresh
  const changeMode = useCallback<
    ComposerHost['options']['permissions']['onChange']
  >(
    (next) => {
      // It can set the agent's mode too, which the pill names.
      void setMode(next).then(() => refreshAgent?.())
    },
    [setMode, refreshAgent],
  )

  const judgeProvider = conversation.sessionMetadata?.judge_provider
  const loadOlder = conversationsCtx?.loadOlderMessages
  const hasOlder = conversation.history?.hasMore === true
  const sentHost: ComposerSentHost = {
    prompts: readPrompts,
    waits: queuedStrip.length > 0,
    loadEarlier:
      loadOlder && hasOlder ? bound(loadOlder, conversation.id) : undefined,
    loadingEarlier: conversation.history?.loadingOlder === true,
    earlierFailed: conversation.history?.error !== undefined,
  }
  const suggestion = useNextPrompt(
    conversation,
    parseNextPromptSetting(chatSettings.settings) === true &&
      visible &&
      !side &&
      !readOnly &&
      !conversation.draft &&
      !conversation.parentId &&
      !harnessBlocked &&
      !isStreaming &&
      !serverWorking &&
      !isWaitingOnAnswer(conversation, false) &&
      queuedStrip.length === 0,
  )

  /* All the composer may use of this chat (`composer/host`). */
  const composerHost: ComposerHost = {
    chat: {
      sessionId: conversation.id,
      composerId,
      externalInput: !side,
      harness: harnessUi ? harnessId : undefined,
      capabilities: harnessControls,
      judge:
        typeof judgeProvider === 'string' && judgeProvider
          ? judgeProvider
          : undefined,
      blocked: harnessBlocked,
      blockedPlaceholder: conversationsCtx
        ? harnessComposerPlaceholder(conversationsCtx.harnessStatus)
        : undefined,
      idlePlaceholder:
        side?.placeholder ??
        idleComposerPlaceholder(
          conversation.agentProfile,
          conversation.messages.length > 0,
        ),
      suggestion,
      inputLabel: side?.placeholder,
      autoFocus:
        (caret === 'box' ||
          (caret === 'free' &&
            mayFocus &&
            (side ? side.autoFocus === true : focusComposerOnOpen))) &&
        !harnessBlocked,
      compact: side?.compact,
      keepsKeysOut,
      showSuggestions: welcome,
      runOn,
      renderSuggestions:
        newChatFacts === undefined
          ? undefined
          : ({ dormant, fill }) =>
              newChatFacts && onOpenChat ? (
                <NewChatRows
                  facts={newChatFacts}
                  chatId={conversation.id}
                  folder={
                    workingDirEnabled ? (conversation.workingDir ?? null) : null
                  }
                  dormant={dormant}
                  onOpenChat={onOpenChat}
                  onFill={fill}
                />
              ) : null,
      header:
        freshSession || side?.quote ? (
          <>
            {freshSession ? (
              <FreshSessionBanner
                starting={freshSession === 'starting'}
                onUndo={keepThisSession}
              />
            ) : null}
            {side?.quote ? (
              <QuoteChip
                quote={side.quote}
                onRemove={side.onRemoveQuote}
                compact={side.compact}
              />
            ) : null}
          </>
        ) : undefined,
    },
    draft: {
      initialText: composerInitialText,
      initialAttachments: composerInitialAttachments,
      syncedAttachments: conversation.draftAttachments,
      stored: storedDraft,
      onTextChange: handleComposerTextChange,
      onAttachmentsChange: handleComposerAttachmentsChange,
    },
    models: {
      selected: effectiveModel ?? side?.locked?.model ?? null,
      options: pickerOptions,
      loading: catalogLoading,
      providers: ownModelList ? ownModels.presentProviders : undefined,
      openRequest: modelPickerOpenRequest,
      locked:
        (modelSwitch.pending && !modelSwitch.checking) ||
        harnessSwitch.pending ||
        (!importedAwaitingSetup && sessionHydrating),
      fixed: side?.locked
        ? { label: side.locked.label, hint: SIDE_CHAT_LOCK_HINT }
        : undefined,
      onSelect: requestModel,
      thinkingLevel,
      onThinkingLevelChange: handleThinkingLevelChange,
      speed,
      onSpeedChange: side ? undefined : handleSpeedChange,
      // Kept by the agent: what comes back is the one option clicked.
      modelOptions: optionsWithAgent ? undefined : conversation.modelOptions,
      onModelOptionsChange: side
        ? undefined
        : optionsWithAgent
          ? pickerAgent
            ? bound(pickForAgent, pickerAgent)
            : undefined
          : conversationsCtx
            ? bound(conversationsCtx.setModelOptions, conversation.id)
            : undefined,
      optionsError: pickerAgent?.error ?? null,
      promptWords,
      harnesses: harnessChoice,
      lockedReason: profileLock,
      switching: modelSwitch.checking,
      several: canAskSeveral
        ? {
            choices: severalNow,
            onChange: bound(setSeveralModels, conversation.id),
          }
        : undefined,
    },
    commands: {
      functions: functionEntries,
      slash: slashCommands,
      skills: chatSkills,
      mentionContext,
      chatTitle,
    },
    files: {
      search: searchFiles,
      searchPullRequests,
      onOpenMention: workingDirEnabled ? handleOpenFileMention : undefined,
      folder: {
        shown: workingDirEnabled && !side,
        pending: (workingDirPending || chatStarting) && !side,
        value: conversation.workingDir ?? null,
        fallback: defaultWorkingDir,
        color: composerProjectColor,
        noProject: workingDirNoProject,
        worktrees: worktreePicker,
        onChange: handleWorkingDirChange,
        error: folderError,
        row: folderRow,
        button: folderButton,
        locked: !folderRow && !mayGetFolder,
        request: folderRequest,
      },
    },
    send: {
      submit: submitFromComposer,
      submitInBackground:
        onOpenNextChat && !side && !readOnly && !conversation.parentId
          ? submitInBackground
          : undefined,
      newChat: conversation.draft === true,
      followUp:
        canJoin && (isStreaming || serverWorking) ? followUp : undefined,
      stop: handleStop,
      resume: resume.resume,
      resuming: resume.resuming,
      // A chat that starts is on its way: Stop ends the wait.
      streaming: streamingIndicator || chatStarting,
      stopping: stopping || stopGoingOut,
      queueWhileStreaming: !!backend.queueMessage,
      submitBlocked: composerBlocked || askingStart,
      whilePreparing:
        preparing > 0 &&
        !submitBlocked &&
        !switching &&
        !stopGoingOut &&
        !startingModelComing &&
        !askingStart
          ? whilePreparing
          : undefined,
      // Blocks that end by themselves: an Enter meanwhile waits for it instead
      // of doing nothing. The folder is checked after every turn.
      holdSubmit:
        askingStart ||
        draftUnclear ||
        sessionHydrating ||
        workingDirResolving ||
        (checkingImportedTurn && !importTurnError) ||
        switching ||
        startingModelComing ||
        preparing > 0 ||
        stopGoingOut,
      dropHeld: failedSwitches,
      dropHeldSubmit: heldSendDrops,
      onHeldDropped: tellNotSent,
      heldSends: heldSendsRef,
      claimDraftSend: claimComposerSend,
      compactBeforeSend:
        compactionOffered && reportedContext
          ? {
              tokens: reportedContext.tokens ?? reportedContext.total,
              keep: keepsHistory,
              onToggle: () => setKeepsHistory(conversation.id, !keepsHistory),
            }
          : undefined,
      onSentByHand: welcome ? noteFirstMessage : undefined,
    },
    sent: side ? undefined : sentHost,
    queue: backend.removeQueued
      ? {
          messages: queuedForEdit,
          onEdit: queuedEdits.edit,
          onReserve: queuedEdits.reserve,
          onRelease: queuedEdits.release,
          onAbandon: queuedEdits.abandon,
          onChange: keepQueuedEdit,
        }
      : undefined,
    onBrowseQueued: setBrowsedQueuedId,
    editQueuedRequest,
    cancelEditRequest,
    options: {
      menu: { shown: offersOptions, openRequest: chatOptionsRequest },
      permissions: {
        shown: approvalEnabled,
        mode: approvalSettings.mode,
        loading: approvalSettings.loading,
        locked: approvalSettings.lockedReason,
        onChange: changeMode,
        note: permissionNote,
      },
      memory: {
        shown: offersMemory,
        bank: conversation.memoryBank ?? null,
        onChange: changeMemoryBank,
      },
      agent: pillOptions(
        agentOptions,
        pickerAgent
          ? modelOptions.find((option) => option.id === effectiveModel)
          : undefined,
      ),
      agentPicker,
    },
    workers: {
      actions: composerActions,
      controls: composerControls?.footer,
      projectControls,
    },
  }
  const showsMeter = hasContext && !hasInjectedContextChip
  const canEditQueued = (id: string) =>
    !!backend.removeQueued &&
    // The box holds the answer to a question.
    !questions.asking &&
    queuedForEdit.some((m) => m.id === id)
  const editQueued = (id: string) =>
    setEditQueuedRequest((prev) => ({ id, nonce: (prev?.nonce ?? 0) + 1 }))
  const canSendQueuedNow = (id: string) =>
    chatCaps.sendQueued &&
    !!backend.sendQueued &&
    !pendingQueueIds.has(id) &&
    !sendingNow.has(id) &&
    canGoNow(
      serverQueued.find((row) => row.id === id),
      isStreaming || serverWorking,
      harnessId === DEFAULT_HARNESS_ID
        ? 'iii'
        : harnessControls.steer
          ? 'steers'
          : 'waits',
    )
  // Another harness's agent has what joined its turn already: what still waits there does not.
  const joinsTurn = (id: string) =>
    harnessId === DEFAULT_HARNESS_ID &&
    serverQueued.some((row) => row.id === id && row.joins)
  const queue =
    !readOnly && visibleQueued.length > 0 ? (
      <QueuedStrip
        rows={visibleQueued.map((row) => ({
          ...row,
          attachments: queuedDrafts.find((draft) => draft.id === row.id)
            ?.attachments,
          editing: row.id === browsedQueuedId,
          joins: joinsTurn(row.id),
        }))}
        onCancelEdit={() => setCancelEditRequest((count) => count + 1)}
        // No edits while they are being delivered: the person would lose.
        draining={drainingQueue}
        // As in T3 there is one Resume, the message box's: it goes on and then
        // sends these. That one is Stop while a turn runs. While it can't go on
        // (a card, a harness that is away), this one still sends them.
        onResume={
          resume.resume || resume.reading ? undefined : heldQueue.resume
        }
        resuming={
          heldQueue.resuming ||
          resume.resuming ||
          !!browsedQueuedId ||
          stopGoingOut
        }
        canEdit={canEditQueued}
        canRemove={(id) => !!backend.removeQueued && !pendingQueueIds.has(id)}
        onEdit={editQueued}
        onRemove={(id) => void removeQueuedRow(id)}
        canMove={(id) => !!backend.moveQueued && !pendingQueueIds.has(id)}
        canSendNow={canSendQueuedNow}
        onSendNow={(id) => void sendQueuedNow(id)}
        onMove={(id, beforeId) => void moveQueuedRow(id, beforeId)}
      />
    ) : undefined
  // The queue's two keys, for the chat that has the focus and before its message
  // box hears them.
  const onQueueKey = (event: React.KeyboardEvent) => {
    const target = event.target as HTMLElement
    const inBox = target.closest('.composer-shell') !== null
    if (
      !queue ||
      event.nativeEvent.isComposing ||
      // A dialog's keys come through here too, though it stands elsewhere.
      !event.currentTarget.contains(target) ||
      // Another field's, a terminal's among them.
      (!inBox && target.closest('input, textarea, [contenteditable="true"]'))
    ) {
      return
    }
    if (matchesKeybinding('queue.sendFirst', event.nativeEvent)) {
      // The chord of the opposite send, too, while a turn runs that a message
      // could join, and else of the send that goes to the next chat: those are
      // about what is written.
      const isSend =
        sendKey === 'mod-enter' &&
        ((canJoin && (isStreaming || serverWorking)) ||
          composerHost.send.submitInBackground !== undefined)
      const draft = isSend ? storedDraft?.() : undefined
      if (
        inBox &&
        (draft?.text.trim() ||
          draft?.attachments.length ||
          (isSend && browsedQueuedId))
      ) {
        return
      }
      event.preventDefault()
      event.stopPropagation()
      const { id, held, unconfirmed } = visibleQueued[0]
      const delivering = drainingQueue && !held
      if (
        !event.repeat &&
        !delivering &&
        // The agent may have it: sent twice only by its own button.
        !unconfirmed &&
        id !== browsedQueuedId &&
        canSendQueuedNow(id)
      ) {
        void sendQueuedNow(id)
      }
      return
    }
    if (
      matchesKeybinding('queue.editLatest', event.nativeEvent) &&
      inBox &&
      // Elsewhere the key moves the caret.
      isCaretAtStart(target) &&
      browsedQueuedId === null
    ) {
      const { id } = visibleQueued[visibleQueued.length - 1]
      if (drainingQueue || !canEditQueued(id)) return
      event.preventDefault()
      event.stopPropagation()
      if (!event.repeat) editQueued(id)
    }
  }

  const questions = useComposerQuestions({
    host: composerHost,
    backend,
    enabled:
      !readOnly && conversation.draft !== true && conversationsCtx !== null,
    loading: sessionHydrating,
    turnBoundary: streamingIndicator,
    generation: composerGeneration,
    chatRef: viewRef,
    seesPictures: () => visionRef.current.supports,
    getMessage: () => ({
      text: conversationsCtx?.getDraftText(conversation.id),
      attachments: conversationsCtx?.getDraftAttachments(conversation.id),
    }),
    addToMessage,
    touch: !focusComposerOnOpen,
    sendMessage: (text) => {
      const waits =
        submitBlocked ||
        submitBlockedRef.current ||
        isStopGoingOut(conversation.id) ||
        !effectiveModel ||
        messageWouldAnswer(conversation.id)
      if (waits)
        heldSendsRef.current.push({
          text,
          settled: beginChatSend(
            conversation.id,
            'an answer waits beside your draft until this chat can take it. Try again once it is sent.',
          ),
        })
      else void handleSubmit({ text, attachments: [] })
    },
    notify: (text) =>
      onAppendMessage(conversation.id, makeSystemNotice(text, 'warn')),
    announce: announcer.announce,
  })
  // Once every question is answered or dismissed there is nothing to wait
  // on, whatever a status not yet re-projected says.
  const showWaitingOnAnswer =
    waitingOnAnswer && (questions.asking || waitingQuestions.length > 0)
  // The composer shows its own; a card has to be found in the transcript.
  const awaitingQuestions = useMemo(
    () => waitingQuestions.filter((each) => !questions.takes(each.questionId)),
    [waitingQuestions, questions.takes],
  )
  const awaitingQuestionIds = useMemo(
    () => awaitingQuestions.map((question) => question.messageId),
    [awaitingQuestions],
  )

  const nowSummary = useClockValue(
    (now) =>
      waitingSummary(waiting, conversation.id, streamingIndicator, now) ?? '',
  )
  const view = (
    <section
      ref={viewRef}
      // Leaving gives up a model switch halfway through its check.
      {...(modelSwitch.pending ? UNMOUNT_WHEN_LEFT : null)}
      onKeyDownCapture={onQueueKey}
      data-chat-session-id={conversation.id}
      data-chat-session-hydrated={conversation.hydrated}
      data-phone-chrome={phoneViewport ? '' : undefined}
      className="conversation-surface @container flex-1 flex flex-col min-w-0 min-h-0"
    >
      {side ? null : (
        <PageHeader
          /* Dark: the header sits on the chat's black canvas, framed by a
 neutral-900 edge on its bottom and sides. */
          className={cn(headerPad, 'dark:bg-panel dark:border-x dark:border-b')}
          onClose={onRequestClose}
          menu={
            windowEntry
              ? [
                  ...(conversation.draft
                    ? []
                    : [
                        {
                          id: 'copy-link',
                          label: 'Copy link',
                          icon: <Link aria-hidden />,
                          onSelect: () =>
                            void copyTextToClipboard(chatLink(conversation.id)),
                        },
                      ]),
                  {
                    id: 'chat-window',
                    label: windowEntry.label,
                    icon: <AppWindow aria-hidden />,
                    disabled: windowEntry.disabled,
                    // The row's end, where a key would be, says why it is off.
                    shortcut: windowEntry.hint,
                    onSelect: windowEntry.run,
                  },
                ]
              : undefined
          }
          actions={
            readOnly ? (
              <OpenInEditorControl folder={conversationWorkingDir} />
            ) : (
              <div className="flex items-center gap-1.5 font-sans text-sm">
                {/* Status sits OUTSIDE the group: it is state, not a control.
                    A dot shows only when it says something (pulsing accent
                    working, red error); a chat that is simply ready has no
                    light. The sr-only word stays mounted while the dot comes
                    and goes, so every change is still announced. It stands
                    first: the buttons after it keep their place.
                    `self-stretch px-1` turns a 6px dot into a full-height
                    hover target. */}
                <span role="status" className="sr-only">
                  {shownStatus}
                </span>
                {shownStatus === 'ready' ? null : (
                  <Tooltip>
                    {/* viewport: phone chrome — hidden from the phone header, touch size */}
                    <TooltipTrigger
                      render={
                        <div
                          data-chat-status-dot=""
                          className="flex size-12 items-center justify-center max-sm:hidden sm:size-10 @5xl:self-stretch @5xl:size-auto @5xl:px-1 @max-[24rem]:w-4"
                        >
                          <StatusDot
                            tone={
                              shownStatus === 'error'
                                ? 'alert'
                                : shownStatus === 'waiting'
                                  ? 'ghost'
                                  : 'accent'
                            }
                            pulse={streamingIndicator}
                          />
                        </div>
                      }
                    />
                    <TooltipContent side="bottom">
                      {shownStatus === 'error' && conversation.statusReason
                        ? `error — ${conversation.statusReason}`
                        : (limitWait?.waits && limitWait.line) || shownStatus}
                    </TooltipContent>
                  </Tooltip>
                )}
                {/* Header read-outs share ONE surface. This system draws no
 lines (index.css:44-52 — rule/rule-2 are transparent in both
 themes), so a group is a fill, not a run of dividers. It also
 keeps the related session metadata visually together.
 The group stays at every pane width; each read-out owns its
 narrow form under a 30rem pane (`@container`, the design
 system's narrow-container threshold): the context meter —
 built-in or the harness chip — drops to its `used/usable`
 counts, the sandbox chip is already `⬚ N`. Under 24rem the
 back arrow and the title come first: the meter keeps its ring
 alone, the group and the status dot tighten, and nothing in
 here ever slides over the title side. */}
                {sessionChips || showsMeter ? (
                  <div className="flex h-7 items-center gap-3 px-1 @max-[24rem]:gap-2 @max-[24rem]:px-0.5">
                    {sessionChips}
                    {showsMeter ? (
                      <ContextUsage
                        messages={conversation.messages}
                        contextWindow={contextWindow}
                        reported={liveContext ?? reportedContext}
                        autocompact={autocompact ?? undefined}
                      />
                    ) : null}
                  </div>
                ) : null}
                <OpenInEditorControl folder={conversationWorkingDir} />
                <ChatPageButtons
                  conversationId={conversation.id}
                  commands={commands}
                  touch={phoneViewport}
                />
                {asideEnabled ? (
                  /* The pane button (§1.3.4): panel-right, panel-right-close
                     while the pane is open beside the chat; on a phone it
                     opens the drawer. No item count on it: a filled number
                     on an icon reads as something waiting to be handled,
                     and these are just what the chat has touched. The
                     count lives on the pane's Context tab. */
                  <IconButton
                    label={
                      asideVisible ? 'Hide context pane' : 'Show context pane'
                    }
                    aria-expanded={asideVisible}
                    data-context-pane-button=""
                    size={phoneViewport ? 'touch' : 'md'}
                    className="relative"
                    onClick={() =>
                      asideVisible
                        ? hideAside()
                        : phoneViewport
                          ? setAsideSheetOpen(true)
                          : showAside('context')
                    }
                  >
                    {asideVisible ? (
                      <PanelRightClose aria-hidden />
                    ) : (
                      <PanelRight aria-hidden />
                    )}
                  </IconButton>
                ) : null}
              </div>
            )
          }
        >
          <div className="flex min-w-0 flex-1 items-center gap-2 font-sans text-sm text-ink-faint">
            {onBack ? (
              <IconButton
                label="Show chats"
                aria-label="show chats"
                // Phone: the app bar's 44px column, so this icon sits
                // straight under the workspace menu's.
                size={phoneViewport ? 'touch' : 'sm'}
                onClick={onBack}
                className={phoneViewport ? 'relative' : 'relative -ml-1'}
              >
                {/* Under a finger the hit area grows to 48px. */}
                <span
                  className="pointer-events-none absolute top-1/2 left-1/2 size-[max(100%,3rem)] -translate-1/2 pointer-fine:hidden"
                  aria-hidden="true"
                />
                <Sidebar aria-hidden className="size-5 shrink-0" />
              </IconButton>
            ) : null}
            <ChatHeader
              titleActions={titleActions}
              conversation={conversation}
              title={panelTitle ?? 'Chat'}
              project={chatProject}
              /* Who runs this chat (D7): the harness's mark before the
 title. A phone's app bar already carries iii's mark, so there it
 shows only for another harness. */
              mark={
                harnessUi &&
                !(phoneViewport && harness.id === DEFAULT_HARNESS_ID) ? (
                  <span
                    role="img"
                    aria-label={`Harness: ${harness.name}`}
                    title={`${harness.name} runs this chat`}
                    data-chat-harness-mark={harness.id}
                    className="mr-2 flex shrink-0 items-center text-ink-faint"
                  >
                    <HarnessMark harness={harness} />
                  </span>
                ) : null
              }
              aside={headerAside}
              // Phone: the chat's name is the screen's title.
              prominent={phoneViewport}
              sidePane={pinned}
              onNewChatInProject={newChatInProject}
              onOpenDetails={openDetails}
              onRename={
                canEditDetails && conversationsCtx
                  ? (title) => conversationsCtx.rename(conversation.id, title)
                  : undefined
              }
              onRemove={onRemove}
              titleRef={titleRef}
            />
          </div>
        </PageHeader>
      )}
      {!side && (chipFolder || chipAccount || chipAutocompact !== null) ? (
        /* The chips row under the header (chat-projects §1.3.4): the
           folder of a chat in a project, its account and its size to
           compact at. The description is not shown here; it
           lives in Conversation details. */
        <div
          data-chat-header-details=""
          className={cn(
            headerPad,
            'flex min-w-0 shrink-0 flex-col gap-1.5 pb-2 font-sans dark:border-x',
          )}
        >
          {chipFolder || chipAccount || chipAutocompact !== null ? (
            /* Pulled out by the chips' own inset so the first one's text
               lines up with the breadcrumb above. */
            <div className="-ml-1.5 flex min-w-0 flex-wrap items-center gap-1">
              {chipFolder ? (
                <span
                  data-folder-chip=""
                  data-keep-mono=""
                  title={chipFolder}
                  className="inline-flex h-6 min-w-0 max-w-72 items-center px-1.5 font-mono text-meta text-ink-faint"
                >
                  <MiddleTruncatePath
                    path={tildePath(chipFolder)}
                    title={chipFolder}
                  />
                </span>
              ) : null}
              {chipAccount ? (
                /* The account chip (§4.3.3, D138): Conversation details on
                   the account row. */
                <Pressable
                  data-account-chip={chipAccount.id}
                  disabled={!canEditDetails}
                  onClick={() => openDetails('account')}
                  title={ACCOUNT_ROW_LABEL}
                  className="inline-flex h-6 max-w-48 items-center gap-1.5 rounded-sm px-1.5 text-xs text-ink-faint enabled:hover:bg-surface-hover enabled:hover:text-ink disabled:opacity-100"
                >
                  <AccountDot color={chipAccount.color} />
                  <span className="truncate">{chipAccount.name}</span>
                </Pressable>
              ) : null}
              {chipAutocompact !== null ? (
                /* The auto-compact chip (§3.3.3): only when a size below
                   the model's limit applies; Conversation details on the
                   Auto-compact row. */
                <Pressable
                  data-autocompact-chip={chipAutocompact}
                  disabled={!canEditDetails}
                  onClick={() => openDetails('autocompact')}
                  title={AUTOCOMPACT_LABEL}
                  className="inline-flex h-6 max-w-48 items-center gap-1.5 rounded-sm px-1.5 text-xs text-ink-faint enabled:hover:bg-surface-hover enabled:hover:text-ink disabled:opacity-100"
                >
                  <span className="truncate">
                    {autocompactChipText(chipAutocompact)}
                  </span>
                </Pressable>
              ) : null}
            </div>
          ) : null}
        </div>
      ) : null}
      {conversationsCtx && !side ? (
        <ConversationDetailsDialog
          open={detailsOpen}
          conversation={conversation}
          onOpenChange={setDetailsOpen}
          initialSection={detailsSection}
          // Its menu, which is gone by then, opened them; a chip is still there.
          returnFocusTo={detailsSection ? undefined : titleRef}
          onSave={(draft) =>
            conversationsCtx.saveDetails(conversation.id, draft)
          }
          projects={chatProjects.available ? chatProjects.projects : undefined}
          provider={chatProvider}
          lockedResolution={lockedAccount ? accountResolution : null}
        />
      ) : null}
      <div
        ref={conversationBodyRef}
        className="chat-conversation-body relative flex min-h-0 flex-1 flex-col"
        data-welcome={welcome || undefined}
      >
        {find.open ? (
          <ChatFindBar
            find={find}
            listRef={viewRef}
            onEscape={() => returnFromFindRef.current?.()}
          />
        ) : null}
        {conversationsCtx ? (
          <FollowLinkedChecks
            linked={linked}
            status={conversation.status}
            chatRef={conversationBodyRef}
            githubAvailable={conversationsCtx.githubAvailable}
            shellAvailable={conversationsCtx.shellAvailable}
            workingDir={conversation.workingDir ?? null}
          />
        ) : null}
        <WelcomeHandoff
          bodyRef={conversationBodyRef}
          welcome={welcome}
          sent={shownMessages.length > 0 || isThinking}
          draft={conversation.draft === true}
          conversationId={conversation.id}
        />
        <ChatFileNavigation
          chatId={conversation.id}
          messages={conversation.messages}
          historyComplete={
            conversation.hydrated !== false &&
            conversation.history?.hasMore !== true
          }
          workingDir={conversation.workingDir ?? null}
          // Not the folder controls' gate: a chat that only reads opens
          // files too, and a missing IDE is offered on the click.
          enabled={backend.id === 'real'}
        >
          <RegisteredObserverStatusProvider
            loaded={observersSnapshotSessionId === conversation.id}
            observersById={observersById}
          >
            <SideChatMarksContext.Provider value={sideChatValue}>
              <SideChatQuotesContext.Provider value={sideQuotesValue}>
                <SideChatRepliesContext.Provider value={sideRepliesValue}>
                  <LimitContexts
                    account={lockedAccount}
                    lastFailureId={lastFailure?.id ?? null}
                    stands={
                      chatCaps.limits ? limitStands(waitRecord, limitNow) : null
                    }
                  >
                    <ReplyHarnessContext.Provider value={replyHarness}>
                      <BackgroundStoreContext.Provider value={backgroundStore}>
                        <GoBackContext.Provider value={goBack.value}>
                          <LinkedItemsContext.Provider value={linked}>
                            <MessageList
                              stepRef={stepRef}
                              turnStepRef={turnStepRef}
                              followEndRef={followEndRef}
                              finding={find.open}
                              findMarks={find.marks}
                              returnFromFindRef={returnFromFindRef}
                              messages={listedMessages}
                              now={
                                showsWaiting || limitWait ? (
                                  <WaitingRow
                                    key={conversation.id}
                                    conversationId={conversation.id}
                                    waiting={waiting}
                                    limit={limitWait}
                                    running={streamingIndicator}
                                    readOnly={readOnly}
                                    onOpenSession={
                                      conversationsCtx?.openConversationInPanel
                                    }
                                    approvalsHere={approvalsHere}
                                    background={backgroundStore}
                                  />
                                ) : undefined
                              }
                              nowSummary={nowSummary || null}
                              header={
                                side && shownMessages.length === 0
                                  ? side.empty
                                  : continuedEmpty
                                    ? continuedLine
                                    : forkedFromAtTop
                              }
                              startedBy={
                                startedByChat(conversation.sessionMetadata) ??
                                startedByLine(conversation.sessionMetadata)
                              }
                              agentName={conversation.agentProfile?.name}
                              composer={
                                readOnly
                                  ? undefined
                                  : {
                                      // The chat's own, also before the engine
                                      // lists its harnesses and in a side chat.
                                      agent: conversation.harness ?? harnessId,
                                      model:
                                        effectiveModel ??
                                        side?.locked?.model ??
                                        null,
                                    }
                              }
                              sessionId={conversation.id}
                              spawnContext={{
                                title: conversation.title,
                                model: effectiveModel,
                                appearance: conversation.subagentAppearance && {
                                  ...conversation.subagentAppearance,
                                  name:
                                    subagentName(conversation) ??
                                    conversation.subagentAppearance.name,
                                },
                              }}
                              transcriptHydrated={
                                conversation.hydrated !== false && !loadingPlace
                              }
                              savedEnd={savedEnd}
                              isThinking={
                                (isThinking || showWaitingOnAnswer) &&
                                !folderSetup
                              }
                              setupCard={
                                folderSetup ? (
                                  <FolderSetupCard
                                    setup={folderSetup}
                                    onCancel={handleStop}
                                    onTryAgain={() =>
                                      chooseSetup(conversation.id, 'again')
                                    }
                                    onWorkLocally={() =>
                                      chooseSetup(conversation.id, 'local')
                                    }
                                  />
                                ) : undefined
                              }
                              waitingOnPerson={showWaitingOnAnswer}
                              turnVisualPhase={turnVisualState.phase}
                              stopping={
                                stopRequested && (isStreaming || serverWorking)
                              }
                              turnKey={turnVisualState.turnKey}
                              thinkingDetail={
                                showWaitingOnAnswer
                                  ? WAITING_ON_ANSWER_LABEL
                                  : chatStarting && makingWorktree
                                    ? 'preparing worktree'
                                    : conversation.status === 'working' &&
                                        conversation.statusReason
                                      ? conversation.statusReason
                                      : (phaseDetail ?? waitingFallback)
                              }
                              density={density}
                              sideChat={side !== undefined}
                              onResolveApproval={resolveApproval}
                              onAlwaysAllow={handleAlwaysAllow}
                              onAnswerHeldCall={answerHeldCall}
                              onResolveFilesystemAccess={
                                handleFilesystemResolve
                              }
                              onManageFilesystemAccess={
                                handleManageFilesystemAccess
                              }
                              onConfigureProvider={handleConfigureProvider}
                              ownModelList={ownModelList}
                              workingDir={conversation.workingDir ?? null}
                              onWorkingDirChange={
                                workingDirEnabled
                                  ? handleWorkingDirChange
                                  : undefined
                              }
                              defaultWorkingDir={defaultWorkingDir}
                              worktreePicker={worktreePicker}
                              workingDirNoProject={workingDirNoProject}
                              workingDirPending={draftFolderPending}
                              welcome={
                                !readOnly && freshChat && !transcriptLoadFailed
                              }
                              observersById={observersById}
                              awaitingQuestionIds={awaitingQuestionIds}
                              onQuestionsOffscreen={handleQuestionsOffscreen}
                              focusMessageId={quoteFocusId ?? focusMessageId}
                              onFocusMessageHandled={() => {
                                setQuoteFocusId(null)
                                handleFocusMessageHandled()
                              }}
                              history={side ? undefined : conversation.history}
                              onLoadOlder={side ? undefined : handleLoadOlder}
                              onLoadActivityEntries={handleLoadActivityEntries}
                              onShowObservers={
                                asideEnabled ? showObservers : undefined
                              }
                              queue={queue}
                              queuedCount={queue ? visibleQueued.length : 0}
                            />
                          </LinkedItemsContext.Provider>
                        </GoBackContext.Provider>
                      </BackgroundStoreContext.Provider>
                    </ReplyHarnessContext.Provider>
                  </LimitContexts>
                </SideChatRepliesContext.Provider>
              </SideChatQuotesContext.Provider>
            </SideChatMarksContext.Provider>
          </RegisteredObserverStatusProvider>
        </ChatFileNavigation>
        <LiveRegion announcement={announcer.announcement} />
        {modelSwitch.dialog}
        {harnessSwitch.dialog}
        {goBack.dialog}
        {readOnly ? (
          <footer className={footerPad}>
            <div className="mx-auto max-w-(--chat-column)">
              {modelSwitchPanel}
              {permissionModePanel}
              {messageMissingPanel}
              {/* A sub-agent's transcript is read-only, and its
                  background items are its own: their tray, and the view its
                  chips and monitor cards open. */}
              <ConversationBackground
                store={backgroundStore}
                tray={!showsWaiting}
                onShowInTranscript={showBackgroundCall}
              />
              {side ? null : <SharedInStrip />}
              <ReadOnlyNote
                conversation={conversation}
                chats={
                  conversationsCtx?.conversationRecords ??
                  conversationsCtx?.conversations ??
                  []
                }
              />
            </div>
          </footer>
        ) : (
          <footer className={footerPad}>
            {fileOpenError ? (
              <p
                role="alert"
                className="mx-auto max-w-(--chat-column) break-words text-xs text-alert"
              >
                {fileOpenError}
              </p>
            ) : null}
            <div className="mx-auto max-w-(--chat-column)">
              {modelSwitchPanel}
              {permissionModePanel}
              {messageMissingPanel}
              {/* While a turn runs its sub-agents stay one click away; after
                  it they stand in the row at the end. */}
              {conversationsCtx && (!showsWaiting || streamingIndicator) ? (
                <ActiveSubagentChips
                  className="mb-1 px-1"
                  conversations={conversationsCtx.conversations}
                  rootSessionId={conversation.id}
                  connectionState={conversationsCtx.connectionState}
                  onOpen={conversationsCtx.openConversationInPanel}
                />
              ) : null}
              <ConversationBackground
                store={backgroundStore}
                tray={!showsWaiting}
                onShowInTranscript={showBackgroundCall}
              />
              <ChecklistStatus key={conversation.id} lists={checklists} />
              {checklistShown(checklists.list) ? (
                <ChecklistDock
                  list={checklists.list}
                  running={streamingIndicator}
                />
              ) : null}
              {goal ? (
                <GoalLine
                  goal={goal}
                  working={streamingIndicator}
                  onChange={readOnly ? undefined : changeThisGoal}
                />
              ) : null}
              <AgentSwitched
                key={`switched-${conversation.id}`}
                sessionId={conversation.id}
              />
              <QuestionNotice
                questions={awaitingQuestions}
                onDismiss={
                  dismissAsk && !readOnly ? dismissQuestion : undefined
                }
                error={
                  dismissError?.sessionId === conversation.id
                    ? dismissError.message
                    : null
                }
                notice={
                  offscreenQuestions
                    ? {
                        next: offscreenQuestions.offscreen.target,
                        direction: offscreenQuestions.offscreen.direction,
                        jumps: offscreenQuestions.jumps,
                      }
                    : null
                }
              />
              <ComposerHarnessNotice
                harness={harness}
                fresh={
                  (freshChat || shownMessages.length > 0) &&
                  isFirstMessageTo(harness.id, shownMessages) &&
                  conversation.hydrated !== false &&
                  !transcriptLoadFailed &&
                  !isThinking
                }
                mode={approvalEnabled ? (approvalSettings.mode ?? null) : null}
                disabled={streamingIndicator || harnessBlocked}
                onFull={(byKey) => {
                  void approvalSettings.setMode('full')
                  if (byKey) requestComposerFocus(composerId)
                }}
              />
              {sessionTurnSummaries ? (
                <div
                  className="flex flex-wrap items-center justify-end gap-1.5 px-1"
                  data-chat-turn-summary-slot
                >
                  {sessionTurnSummaries}
                </div>
              ) : null}
              {checkingImportedTurn && !importTurnError && (
                <p role="status" className="mb-2 px-1 text-sm text-ink-faint">
                  Checking chat state…
                </p>
              )}
              {importTurnError && (
                <StatusPanel
                  role="alert"
                  variant="alert"
                  className="mb-2"
                  icon={<TriangleAlert className="h-full w-full" />}
                  headline="Could not check conversation state"
                  detail={importTurnError}
                  action={
                    <Button
                      variant="pill"
                      size="sm"
                      onClick={() => {
                        setImportTurnError(null)
                        setImportedTurnEstablished(null)
                        setImportCheck((attempt) => attempt + 1)
                      }}
                    >
                      Retry
                    </Button>
                  }
                />
              )}
              {importNeedsSetup && (
                <p role="status" className="mb-2 px-1 text-sm text-ink-faint">
                  Choose an ADE model and working directory to continue this
                  conversation.
                  {!workingDirEnabled &&
                    ' The working-directory picker requires the shell worker.'}
                </p>
              )}
              {/* A settled one says so, and an archived one can't be. */}
              {conversation.settled ||
              archive?.chats.some(({ id }) => id === conversation.id) ? null : (
                <SettlesWhen
                  observers={mergedObservers}
                  onRemove={async (id) => {
                    await backend.disposeObserver?.(id, conversation.id)
                    setSessionObservers((rows) =>
                      rows.filter((row) => row.id !== id),
                    )
                    refreshObservers()
                  }}
                  onRemoved={(keyboard) => {
                    if (keyboard) requestComposerFocus(composerId)
                  }}
                />
              )}
              {statusLine}
              {/* The harness holds the session to the functions it was opened
                  with, so nothing typed here brings back another. A fork
                  carries the id of the chat it came from: it isn't held. */}
              {conversation.sessionMetadata?.held_to_reads ===
                conversation.id && (
                <p
                  data-held-to-reads=""
                  className="mb-1 px-1 font-inter text-xs text-ink-faint"
                >
                  This chat only reads. Open a new chat to change things.
                </p>
              )}
              {projectCloneBanner}
              {side?.metaLine ? (
                <p
                  data-side-chat-meta=""
                  className="mb-1 truncate px-1 font-inter text-xs text-ink-faint"
                >
                  {side.metaLine}
                </p>
              ) : null}
              {folderMissing ? (
                <MissingFolderNotice
                  path={missingDir}
                  checking={workingDirResolving}
                  onCheck={() => void checkFolderAgain()}
                  worktree={
                    lostWorktree?.dir === missingDir
                      ? {
                          branch: lostWorktree.branch,
                          onBringBack: () => void goOnInWorktree(),
                        }
                      : undefined
                  }
                  // A side chat works where its chat did: the harness holds it.
                  elsewhere={
                    sideLocked
                      ? undefined
                      : {
                          // The running turn stays in the folder it began in.
                          locked:
                            turnRunning || harnessBlocked || leavingProject,
                          onChoose: () => setChoosingFolder(true),
                          onWithoutProject: () => void goOnWithoutProject(),
                        }
                  }
                />
              ) : null}
              {choosingFolder ? (
                <OpenFolderPicker
                  open
                  onOpenChange={setChoosingFolder}
                  onAdded={goOnInFolder}
                />
              ) : null}
              {usageLimits.shown ? (
                <UsageLimitsPanel
                  limits={usageLimits.shown}
                  current={
                    accountResolution
                      ? accountResolution.account
                      : chatAccountOf(
                          usageLimits.shown.family,
                          conversation.sessionMetadata,
                          chatProjects.projects.find(
                            ({ id }) => id === conversation.projectId,
                          ),
                          runsOn === DEFAULT_HARNESS_ID,
                        )
                  }
                  onClose={() => {
                    usageLimits.close()
                    requestComposerFocus(composerId)
                  }}
                />
              ) : null}
              {limitCard ? (
                <LimitCard
                  model={limitCard}
                  data={claudeAccounts}
                  time={{ now: limitNow, preferences }}
                  locked={lockedAccount}
                  followsGlobal={
                    accountResolution?.source === 'global' &&
                    limitCard.account === claudeAccounts.claude?.global
                  }
                  onPin={pinConversationAccount}
                  onSetGlobal={switchGlobalAccount}
                  onRetry={retryFailedTurn}
                  onOpenAccounts={() => requestClaudeAccountsDialog()}
                  onDismiss={() => {
                    dismissLimit(conversation.id, limitCard.key)
                    setLimitTick((tick) => tick + 1)
                  }}
                />
              ) : null}
              {side ? null : <SharedInStrip composerId={composerId} />}
              {questions.panel ? (
                <ChatFileNavigation
                  messages={conversation.messages}
                  workingDir={conversation.workingDir ?? null}
                  enabled={workingDirEnabled}
                >
                  {questions.panel}
                </ChatFileNavigation>
              ) : null}
              <KeptComposer
                key={questions.composerKey}
                host={questions.host}
                choice={composerChoice}
              />
            </div>
          </footer>
        )}
      </div>
      {workingDirEnabled ? (
        <FilesystemAccessDialog
          open={filesystemDialogOpen}
          onOpenChange={setFilesystemDialogOpen}
          workingDir={conversation.workingDir ?? null}
          grants={filesystemGrants.grants}
          grantsSupported={filesystemGrants.supported}
          onRevoke={filesystemGrants.revoke}
          onRefreshGrants={filesystemGrants.refresh}
          sessionBusy={streamingIndicator}
          workspaceScoped={approvalEnabled}
        />
      ) : null}
    </section>
  )
  const chat = (
    <SteerMarksContext.Provider value={steerMarks}>
      {view}
    </SteerMarksContext.Provider>
  )
  const linkedView = (
    <LinkedChatContext.Provider
      value={side || conversation.draft ? null : conversation.id}
    >
      {chat}
    </LinkedChatContext.Provider>
  )
  if (!asideAvailable) {
    return (
      <ProviderAccountsProvider value={providerAccounts}>
        {linkedView}
      </ProviderAccountsProvider>
    )
  }
  // The frame stays from the first render, so the panel arriving with the
  // first send does not remount the chat under it.
  return (
    <ProviderAccountsProvider value={providerAccounts}>
      <div
        className={`flex min-h-0 min-w-0 flex-1${asideSide === 'left' ? ' flex-row-reverse' : ''}`}
      >
        <ForkContext.Provider value={side ? null : forkLinks}>
          {linkedView}
        </ForkContext.Provider>
        {asideEnabled ? (
          <>
            <SelectionToolbar read={readSelection} onAsk={askInSideChat} />
            <ChatAside
              conversation={conversation}
              side={asideSide}
              phone={phoneViewport}
              sheetOpen={asideSheetOpen}
              onSheetOpenChange={setAsideSheetOpen}
              request={asideRequest}
              hideRequest={asideHideSeq}
              observers={mergedObservers}
              observerEvents={observerEvents}
              observersListed={observersSnapshotSessionId === conversation.id}
              onDisposeObserver={handleDisposeObserver}
              landBlocked={worktreeInfo?.lifecycle === 'land-blocked'}
              pendingQuote={pendingQuote}
              onPendingQuoteChange={setPendingQuote}
              contextItems={contextItems.items}
              finishedChecklists={checklists.finished}
              itemCount={contextCount}
              engineSideChats={engineSideChats}
              onSideChatsChanged={contextItems.refresh}
              onShowInConversation={showInConversation}
              onVisibleChange={(visible, sideChat) => {
                setAsideVisible(visible)
                setSideChatVisible(sideChat)
              }}
              onJumpToMessage={(id) => {
                // A source outside the loaded history would leave the jump
                // pending until some later page happened to load it.
                if (messagesRef.current.some((message) => message.id === id)) {
                  setQuoteFocusId(id)
                }
              }}
              onAskAgent={askAgent}
              folder={folderChoice}
              onNewChatHere={newChatHere}
              onNewChatWith={newChatWith}
            />
          </>
        ) : null}
      </div>
    </ProviderAccountsProvider>
  )
}
