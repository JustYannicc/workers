import { Loader2, Plus, Square, TriangleAlert, X } from '@iii-workers/icons'
import {
  $createParagraphNode,
  $createTextNode,
  $getNodeByKey,
  $getRoot,
  $getSelection,
  $isElementNode,
  $isNodeSelection,
  $isRangeSelection,
  CLEAR_HISTORY_COMMAND,
  $setSelection,
  COMMAND_PRIORITY_CRITICAL,
  COPY_COMMAND,
  CUT_COMMAND,
  type LexicalEditor,
  type LexicalNode,
  mergeRegister,
  PASTE_COMMAND,
  SKIP_DOM_SELECTION_TAG,
} from 'lexical'
import { motion, useReducedMotion } from 'motion/react'
import {
  type ReactNode,
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from 'react'
import { PermissionButton } from '@/components/permissions/PermissionButton'
import { PermissionModePicker } from '@/components/permissions/PermissionModePicker'
import { PermissionNotePill } from '@/components/permissions/PermissionNotePill'
import { Button } from '@/components/shadcn/button'
import { IconButton } from '@/components/ui/IconButton'
import { Pressable } from '@/components/ui/Pressable'
import { UNMOUNT_WHEN_LEFT } from '@/components/workspace/kept-workspaces'
import { uid } from '@/hooks/use-conversations'
import { isTyping } from '@/hooks/use-keybindings'
import { MOBILE_LAYOUT_QUERY, useMediaQuery } from '@/hooks/use-media-query'
import type { NextPrompt } from '@/hooks/use-next-prompt'
import type { WorktreeChoice } from '@/hooks/use-worktree-choice'
import {
  type DraftAttachmentChange,
  type DraftPlaces,
  mergeSyncedAttachments,
  restoredDraftAttachment,
  withoutPlace,
} from '@/lib/attachments/draft-attachments'
import {
  areAttachments,
  attachmentsFromFiles,
  foldersNotice,
  formatMegabytes,
  MAX_ATTACHMENT_BYTES,
  splitOversized,
} from '@/lib/attachments/from-files'
import { withOwnNames } from '@/lib/attachments/names'
import { chipsInOrder, promptPieces } from '@/lib/attachments/placement'
import {
  attachmentsFromPromptClipboard,
  hasPromptOffsets,
  type PromptClipboardPayload,
  promptClipboardEntries,
  promptClipboardPayload,
  readPromptClipboard,
  writePromptClipboard,
} from '@/lib/attachments/prompt-clipboard'
import { requestsRule } from '@/lib/backend/acp-options'
import type { PermissionMode } from '@/lib/backend/approval-settings'
import type { ProjectColor } from '@/lib/backend/projects'
import type { PermissionNote } from '@/lib/chat-permissions'
import {
  claimHeldFiles,
  markComposerUsed,
  onComposerAttach,
  onComposerInsert,
  registerComposer,
} from '@/lib/composer-insert'
import { isConnectionGone, useConnectionGone } from '@/lib/engine-return'
import type { FileMentionRef } from '@/lib/file-mention-token'
import type { FileSearchFn } from '@/lib/file-search'
import { type FollowUp, oppositeBinding } from '@/lib/follow-up'
import type { FunctionEntry } from '@/lib/functions'
import {
  ALL_HARNESS_CAPABILITIES,
  type HarnessCapabilities,
} from '@/lib/harnesses'
import { bindingMatchesEvent, formatBinding, shortcutPlatform } from '@/lib/keybindings/bindings'
import type { MentionSearchContext } from '@/lib/mentions/types'
import type { ProviderListEntry } from '@/lib/models-catalog'
import { sendBinding, type SendTo, useSendKey } from '@/lib/send-key'
import type { SlashCommand } from '@/lib/slash-commands'
import { cn } from '@/lib/utils'
import { DEFAULT_SPEED } from '@/types/chat'
import type {
  Attachment,
  ModelId,
  ModelOption,
  SpeedLevel,
  ThinkingLevel,
} from '@/types/chat'
import { AttachmentButton } from './AttachmentButton'
import { GENERIC_COMPOSER_PLACEHOLDER } from './agent-defaults'
import { AgentOptionsMenu } from './agent-options/AgentOptionsMenu'
import type { AgentOptionsHandle } from './agent-options/use-agent-options'
import { BankPicker } from './BankPicker'
import { ResumeGlyph, SendGlyph } from './ChatGlyphs'
import { ChatSettingsSheet } from './ChatSettingsSheet'
import { writeReference } from './pasted-keys/draft'
import { usePastedKeysInDraft } from './pasted-keys/use-pasted-keys'
import { ComposerModelPicker } from './ComposerModelPicker'
import { ComposerPlace } from './composer/ComposerPlace'
import type {
  ComposerSendHost,
  ComposerSubmitPayload,
  HeldDropReason,
} from './composer/host'
import {
  suggestionPlaceholder,
  UseSuggestion,
} from './composer/next-prompt/NextPromptHint'
import { useNextPromptKeys } from './composer/next-prompt/use-next-prompt-keys'
import { useSuggestionRoom } from './composer/next-prompt/use-suggestion-room'
import { type FolderRequest, focusProjectControl } from './folder-request'
import { MODELS_LOAD_WITHIN_MS } from './composer/host'
import { StarterPrompts } from './StarterPrompts'
import { useStopLanded } from './use-stop-landed'
import './conversation-design.css'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/shadcn/tooltip'
import { composerCardClass } from './composer-chrome'
import { stageComposerHandoff } from './composer-handoff'
import {
  DirectoryPicker,
  type FolderPickerProps,
  type WorktreePickerOptions,
} from './DirectoryPicker'
import { clearEditor, LexicalShell, loadEditorText } from './LexicalShell'
import {
  $chipOffsetsInSelection,
  $insertAttachmentNodes,
  $isAttachmentNode,
  AttachmentNode,
  type AttachmentPlacement,
  attachmentIdOf,
} from './lexical/AttachmentNode'
import { ComposerAttachmentsContext } from './lexical/attachment-context'
import {
  $exportComposerMarkdown,
  $exportComposerMarkdownWithChips,
  $fillComposerMarkdown,
} from './lexical/composer-markdown'
import {
  $attachmentIdsInDraft,
  $fillPromptWithChips,
  $insertPromptWithChips,
} from './lexical/paste-prompt'
import { $insertWorkerMention } from './lexical/WorkerMentionNode'
import {
  nextEffort,
  steppedEffort,
  toggledFast,
} from './model-picker/lib/iii-models'
import type { ProviderOptionSelection } from './model-picker/lib/types'
import type { HarnessChoice } from './model-picker/types'
import {
  type ComposerDraft,
  draftToReturn,
  type HistoryTarget,
  nextHistoryTarget,
  queuedTargetFor,
} from './queue-history'
import { isForSend, sendClicked } from './send-clicked'
import { CYCLE_EFFORT_BINDING, effortStep, TOGGLE_FAST_BINDING } from './speed'
import { mentionDroppedChat, useFileDrop } from './use-file-drop'

// viewport: phone chrome — the sm and md utilities here are the console's
// phone-vs-desktop presentation (touch sizes, 16px text, sheet vs popover),
// not pane layout; see viewport-breakpoint-conformance.test.ts.

const WIDE_TOOLBAR_QUERY = '(min-width: 640px)'

/** How long after the list of models a chat may still get its own. */
const NO_MODEL_AFTER_MS = 1_000

/** The chosen send key spelled for this keyboard: ↵, ⌘↵, ⌥↵ or ⇧↵. */
function sendShortcutLabel(binding: string): string {
  const platform = shortcutPlatform()
  return formatBinding(binding, platform).join(platform === 'mac' ? '' : '+')
}

function subscribeWideToolbar(onChange: () => void): () => void {
  if (typeof window.matchMedia !== 'function') return () => {}
  const query = window.matchMedia(WIDE_TOOLBAR_QUERY)
  query.addEventListener('change', onChange)
  return () => query.removeEventListener('change', onChange)
}

function readWideToolbar(): boolean {
  if (typeof window.matchMedia !== 'function') return true
  return window.matchMedia(WIDE_TOOLBAR_QUERY).matches
}

/**
 * Injected composer actions are stateful components (a microphone holds a
 * capture session), so they must mount once. The two toolbar layouts are
 * both in the DOM and only CSS hides one, so this slot mounts its children
 * in the layout that is currently visible and nothing in the other.
 */
function ComposerActionsSlot({
  layout,
  children,
}: {
  layout: 'narrow' | 'wide'
  children: ReactNode
}) {
  const wide = useSyncExternalStore(
    subscribeWideToolbar,
    readWideToolbar,
    () => true,
  )
  if (!children) return null
  const visible = wide ? layout === 'wide' : layout === 'narrow'
  return visible ? children : null
}

/** Round icon action button (send / queue / stop) at the composer's edge. */
const actionButtonClass = cn(
  'composer-action inline-flex size-11 shrink-0 items-center justify-center rounded-lg sm:size-10',
  // Idle → armed eases the fill in; the press itself is the spring below.
  'transition-[background-color,color,box-shadow] duration-200 ease-out',
  'disabled:opacity-40',
)

/** The send / stop button: Pressable's focus ring, with motion's press spring. */
const MotionPressable = motion.create(Pressable)

/** Send/stop is armed: inverted ink fill (light chip in dark mode), lifted. */
const actionReadyClass =
  'bg-primary text-primary-foreground shadow-[0_1px_2px_rgb(0_0_0/0.16),0_2px_8px_-2px_rgb(0_0_0/0.24)] hover:bg-primary/90'

/** Composer is empty: a quiet outlined chip that recedes into the surface. */
const actionIdleClass =
  'bg-transparent text-ink-faint ring-1 ring-edge ring-inset hover:bg-surface-hover hover:text-ink'

/** The action's press: a quick spring, a touch of give on hover. */
const actionPressVariants = {
  rest: { scale: 1 },
  hover: { scale: 1.06 },
  pressed: { scale: 0.96 },
}
const actionPressSpring = {
  type: 'spring',
  stiffness: 520,
  damping: 26,
  mass: 0.6,
} as const

interface PendingSubmit {
  text: string
  /** The person's Enter; false for an insert that asked to be sent. */
  own: boolean
  /** Where the person's Enter sends it; here when it isn't said. */
  to?: SendTo
  /** How many texts of pages waited already: they go first. */
  behind?: number
  /** It does the opposite of the follow-up setting. */
  opposite?: boolean
  /** The folder it was sent in; none was known while the chat still loaded. */
  folder?: string | null
  /** When it began to wait. */
  since?: number
}

const WAITS_TO_SEND = 'Goes out as soon as the chat can send'

/** The project row chevron folds the editor away on phones. */
export interface ComposerProps {
  model: ModelId | null
  modelOptions: ModelOption[]
  catalogLoading?: boolean
  /** Increment to open the visible model picker from an external CTA. */
  modelPickerOpenRequest?: number
  /** What the picker then searches for (`/model opus`). */
  modelPickerOpenQuery?: string
  /** The model can't be changed now: a switch or the first read is under way. */
  modelLocked?: boolean
  /** Messages wait that run on what is picked: model, effort and speed can be changed
   *  while the agent works. */
  picksForQueued?: boolean
  /**
   * A side chat's lock (chat-projects §2.3.2): the model label with a lock
   * instead of the picker, and what a tap on it says.
   */
  lockedModel?: { label: string; hint: string }
  /**
   * Per-conversation permission mode (manual / auto / full). Owned by
   * the backend `approval_settings` scope; ChatView passes the loaded
   * value here. While loading, the picker disables.
   */
  permissionMode: PermissionMode | null
  /** Why this console may not change it, when it may not. */
  permissionModeLocked?: string | null
  permissionModeLoading?: boolean
  /**
   * Whether to render the manual/auto/full permission-mode picker. Hidden when
   * the optional approval-gate worker is absent (nothing to control). Defaults
   * to `true` so existing callers / Storybook keep the picker.
   */
  showPermissionMode?: boolean
  /**
   * What holds in a chat the mode above does not decide, shown in its place:
   * Claude Code's own mode, or that nothing asks.
   */
  permissionNote?: PermissionNote | null
  thinkingLevel: ThinkingLevel
  /** This chat's inference speed; shown for models that advertise a tier. */
  speed?: SpeedLevel
  /** Absent hides the Speed switch. */
  onSpeedChange?: (next: SpeedLevel) => void
  /** See `ComposerModelsHost.modelOptions`; `modelOptions` here is the catalog. */
  modelOptionChoices?: ProviderOptionSelection[]
  onModelOptionsChange?: (next: ProviderOptionSelection[]) => void
  modelOptionsError?: string | null
  /** Show the per-session working-directory picker (real backend only). */
  showWorkingDir?: boolean
  /** The working-directory picker's worker is still being probed: hold the
   *  picker's place, disabled, so its arrival moves nothing. */
  workingDirPending?: boolean
  workingDir?: string | null
  /** A new chat's "No project" choice in the folder picker; absent hides it. */
  workingDirNoProject?: { selected: boolean; onSelect: () => void }
  /** Show the memory bank picker (memory worker present, real backend). */
  showMemoryBank?: boolean
  /** This chat's memory bank; null = the worker's default bank. */
  memoryBank?: string | null
  onMemoryBankChange?: (next: string | null) => void
  /** An ACP agent's mode and other options for this chat; null hides them. */
  agentOptions?: AgentOptionsHandle | null
  /**
   * When true, the picker renders read-only. NOT set after the first send —
   * the working dir stays re-scopable mid-conversation (ChatView always
   * passes `false`); this exists for callers that want a genuinely locked
   * picker (e.g. an embedded/read-only surface).
   */
  workingDirLocked?: boolean
  /** What is wrong with the folder (gone, can't be reached): the row says it. */
  workingDirError?: string | null
  /** Stack default folder — pinned "default" row in the picker. */
  defaultWorkingDir?: string | null
  /** Worktrees tab in the picker (real backend + worktree worker only). */
  worktreePicker?: WorktreePickerOptions
  onModelChange: (next: ModelId, thinkingLevel?: ThinkingLevel) => unknown
  onWorkingDirChange?: (next: string) => void
  onThinkingLevelChange: (next: ThinkingLevel) => void
  onPermissionModeChange: (next: PermissionMode) => void
  onSubmit: (payload: ComposerSubmitPayload) => void
  /** The `/` commands the page around the composer carries out itself. */
  slashCommands?: readonly SlashCommand[]
  /** Send, and go on in another new chat. Absent where that isn't offered. */
  onSubmitInBackground?: ComposerSendHost['submitInBackground']
  /** This chat has no message yet. */
  newChat?: boolean
  onStop?: () => void
  /** The chat stopped before it was done and can go on: with nothing written,
   *  the send button does that. */
  onResume?: () => void
  /** Resume was pressed and is not answered yet. */
  resuming?: boolean
  /** A stop was requested and the server hasn't finalized the turn yet. */
  stopping?: boolean
  isStreaming?: boolean
  /**
   * When true, the editor stays unlocked while streaming: a submit queues the
   * message on the running turn (delivered when the stream ends) and the stop
   * button stays available. When false (mock backends), streaming locks the
   * editor as before.
   */
  queueWhileStreaming?: boolean
  /** What a message sent now does with the running turn. Absent while there is none it
   *  could join: then there is no choice. */
  followUp?: FollowUp
  /** External lock (e.g. harness not installed). Editor + send disabled. */
  blocked?: boolean
  /** Prevent sending without locking the editor (e.g. transcript hydration). */
  submitBlocked?: boolean
  /** Counts up when what a held send waited for did not happen (a model
   *  switch that failed): the send is off, its text stays in the editor. */
  dropHeld?: number
  /** A held send is off, because of `dropHeld`, because the chat came into a
   *  block that `holdSubmit` does not wait for, or because the composer went
   *  away. Say so: nothing went out. */
  onHeldDropped?: (why: HeldDropReason) => void
  /** The person sent, and `holdSubmit` holds it: `onSubmit` comes later. */
  onHeld?: () => void
  /**
   * While true, a send that `submitBlocked` stops is held instead of ignored:
   * it goes as soon as the composer can send, unless the draft was changed
   * since. For a block that ends by itself, such as the transcript read of
   * a chat that has just opened, where an Enter would otherwise do nothing.
   */
  holdSubmit?: boolean
  /** A message before this one is still on its way. A text a page asks to send
   *  waits beside the draft then, not in the editor, where typing would call it
   *  off. */
  insertsWait?: boolean
  /**
   * Goes up when a held send must not go by itself any more: the chat's folder
   * is gone, or the person pressed Stop. The text stays, and only a new send
   * sends it. The same goes for a `workingDir` that changed since.
   */
  dropHeldSubmit?: number
  /**
   * Where inserts that send themselves wait beside a draft while the
   * composer cannot send. The host's, so a remount does not lose them.
   */
  heldSends?: { readonly current: string[] }
  /**
   * Claims a send someone already decided for this chat's draft (see
   * `sendDraftWhenReady`), answering the text it was decided for. Asked the
   * first time the composer can send; the draft goes only if it still holds
   * that text.
   */
  claimDraftSend?: () => string | undefined
  /** The person sent this themselves, with Enter or the button; told before
   *  `onSubmit`, which gets every message. */
  onSentByHand?: (sent: {
    text: string
    /** They wrote in the box: the page did not put all of it there. */
    typed: boolean
    withFiles: boolean
  }) => void
  /** Placeholder while `blocked` is true. */
  blockedPlaceholder?: string
  /**
   * Hint while the editor is idle and empty — the selected profile's example
   * before the first message. Only ever a placeholder: it never becomes
   * draft text, and the editor keeps its `message composer` label.
   */
  idlePlaceholder?: string
  /** What the person might write next, in the placeholder's place. */
  suggestion?: NextPrompt
  /**
   * The editor's accessible name when it is not the chat's own composer (a
   * side chat's: "Ask aside…"); default `message composer`.
   */
  inputLabel?: string
  /**
   * Put the caret in the editor on mount. The caller decides, because only it
   * knows whether focus is welcome: on a touch device it raises the on-screen
   * keyboard over the conversation, which is worse than aiming once.
   */
  autoFocus?: boolean
  /**
   * Take inserts, attachments and focus requests from other surfaces (on by
   * default). A side chat's composer turns it off: those belong to the main
   * chat.
   */
  externalInput?: boolean
  /** This composer's address on the insert bus (`lib/composer-insert`):
 with several chats open, an insert or a focus request reaches one
 composer only. Generated when absent. */
  composerId?: string
  /** The chat session this composer sends into: an insert addressed to that
      session (`host.chat.compose({ sessionId })`) reaches this composer. */
  sessionId?: string
  /** The session the draft's chips are stored under (their `attachmentId`):
      a copy names it so the chips can be fetched again in another tab. */
  attachmentSessionId?: string
  /** Catch pasted keys while the private form catalog loads (null). */
  keepsKeysOut?: boolean | null
  /** Shown at the top of the card, above attachments: a side chat's quote. */
  header?: ReactNode
  /**
   * On a phone, one row: settings (+, attachments included), the field and
   * send. For the side chat, where every line counts; the agent and model
   * pickers live in the settings sheet. Wider layouts are unchanged.
   */
  compact?: boolean
  /** Initial editor content (applied once on mount). */
  initialContent?: (editor: LexicalEditor) => void
  /**
   * Plain-text sugar for `initialContent` (applied once on mount): seeds the
   * editor AND the internal text state, so a restored draft submits without
   * requiring a keystroke first. Ignored when `initialContent` is given.
   */
  initialText?: string
  /**
   * Live text of the user's draft, fired on every editor change EXCEPT while
   * a queued message is being browsed/edited (that text is not the draft).
   * Powers the per-session draft persistence.
   */
  onTextChange?: (text: string, places?: DraftPlaces) => void
  /** Initial attachment chips (applied once on mount). */
  initialAttachments?: Attachment[]
  /** The draft as the host keeps it now: what comes back into the editor when
   *  an edited queued message has left it. */
  storedDraft?: () => ComposerDraft
  /** Bumped to give up the edit of a queued message (the strip's Cancel). */
  cancelEditRequest?: number
  /**
   * The live chip list, fired whenever it changes by a user gesture or a
   * submit — never while a queued message is being browsed (those chips are
   * not the draft). `reason` tells the per-session draft persistence whether
   * a vanished chip was removed by hand (release its stored bytes) or went
   * out on a message (keep them).
   */
  onAttachmentsChange?: (
    attachments: Attachment[],
    change: DraftAttachmentChange,
  ) => void
  /**
   * What the host has since learned about chips already in the composer: the
   * server id once a draft upload lands, the bytes and thumbnail once a
   * restored chip is hydrated. Folded into the matching chips by id; never
   * adds or removes one (the composer owns WHICH chips there are).
   */
  syncedAttachments?: Attachment[]
  /**
   * Injected toolbar actions rendered beside the attach button (the
   * `host.chat.registerComposerAction` slot), already built by the host.
   */
  composerActions?: ReactNode
  agentPicker?: ReactNode
  /** Every harness, for the model picker (`ComposerModelsHost`). */
  harnessChoice?: HarnessChoice
  /** An agent profile sets model, effort and speed: the picker says so. */
  modelLockedReason?: string | null
  /** See `ComposerModelsHost.switching`. */
  modelSwitching?: boolean
  /**
   * The controls the conversation's harness takes (D10): without `model`
   * there is no model picker (unless another harness can be picked in it), without `effort` no effort slider, without
   * `attachments` no attach button. Absent = every control.
   */
  harnessControls?: HarnessCapabilities
  /** The conversation's harness: one other than iii lists its own `/` commands. */
  harness?: string
  /**
   * The model picker's groups when the list is not the chat context's (a
   * conversation on another harness, D15): that harness's providers, with
   * no provider setup (which configures iii's model layer).
   */
  modelProviders?: ProviderListEntry[]
  /** Starter prompts fill this composer without sending. */
  showSuggestions?: boolean
  /** What stands under the box instead of the starter prompts. */
  renderSuggestions?: (box: {
    /** Something is typed or attached. */
    dormant: boolean
    fill: (prompt: string) => void
  }) => ReactNode
  /**
   * Injected per-session settings rendered beside the model picker (the
   * `host.chat.registerComposerControl` slot), already built by the host.
   */
  composerControls?: ReactNode
  /**
   * The same slot's `placement: 'project'` controls, rendered in the
   * working-directory strip right after the folder.
   */
  projectControls?: ReactNode
  /** The chat's project colour: the folder chip's folder wears it. */
  projectColor?: ProjectColor
  /**
   * Off once the chat has started (`shouldShowFolderRow`): the folder and
   * its controls are in the Context pane then.
   */
  folderRow?: boolean
  /** Whether a new chat gets a worktree of its own; without it no choice. */
  worktreeChoice?: WorktreeChoice
  /** An ask from the palette to change the folder or the branch here. */
  folderRequest?: FolderRequest
  /** A new chat's row has the folder: its headline has none (no project yet). */
  folderInRow?: boolean
  /** Open the picker in a new chat's headline, where its folder stands. */
  openInHeadline?: () => void
  functionEntries?: FunctionEntry[]
  /**
   * File search under `workingDir` for the `@` / `#` menus. Absent (mock
   * backends, no shell) = the menus offer functions only.
   */
  searchFiles?: FileSearchFn
  /**
   * Where worker mention searches (`@kanban:…`) are asked from: this chat's
   * session and folder.
   */
  mentionContext?: MentionSearchContext
  /**
   * The title of a chat dragged in from the chat list; `undefined` for one
   * that is not known. Absent = no chat can be dropped here.
   */
  chatTitle?: (id: string) => string | undefined
  /**
   * Open a mentioned file where it can be read (the shell explorer, on the
   * referenced lines) when its pill is clicked. Absent = clicking a pill
   * only selects it.
   */
  onOpenFileMention?: (ref: FileMentionRef) => void
  /**
   * Queued messages the composer can browse+edit with ↑/↓, oldest→newest.
   * Browsing into one reserves it (`onReserveQueued`): the host takes it
   * out of the queue so it cannot go to the agent mid-edit. When set
   * alongside `onEditQueued`, ↑/↓ cycle.
   */
  queuedForEdit?: Array<{ id: string; text: string; attachments: Attachment[] }>
  /**
   * Submit while browsing a queued message: send the edit with the new text
   * + attachments, or remove the message when the payload is `null`
   * (submitting an emptied composer). Given its id.
   */
  onEditQueued?: (
    id: string,
    payload: { text: string; attachments: Attachment[] } | null,
  ) => void
  /**
   * Browsing reached this queued message: take it out of the queue. Resolves
   * `false` when it had already gone to the agent — the composer then drops
   * its copy rather than send the message twice.
   */
  onReserveQueued?: (id: string) => Promise<boolean>
  /** Browsing left this queued message unchanged: put it back in the queue. */
  onReleaseQueued?: (id: string) => void
  /**
   * The composer is unmounting while it holds a browsed queued message (with
   * whatever the person typed): the host keeps it so the only copy is not lost.
   * `delivered`: the chat has the message already, only a change is worth
   * keeping. `changed`: it is one, also when nobody knows the original.
   */
  onAbandonQueued?: (
    id: string,
    payload: { text: string; attachments: Attachment[] },
    delivered?: boolean,
    changed?: boolean,
  ) => void
  /** Which queued message is being browsed (`null` = live draft), for highlight. */
  onBrowseChange?: (id: string | null) => void
  /** The queued message being edited changed in the editor. */
  onQueuedEditChange?: (
    id: string,
    payload: { text: string; attachments: Attachment[] },
  ) => void
  /**
   * Load this queued message for editing (the strip's Edit). A new `nonce`
   * is a new request. A draft is set aside meanwhile. `edit`: with these words
   * and files, of an edit that a reload cut off.
   */
  editQueuedRequest?: {
    id: string
    nonce: number
    edit?: { text: string; attachments: Attachment[] }
  }
}

/** Where each chip stands in the text the editor holds, the first place of one
 * that stands twice. */
function chipPlaces(editor: LexicalEditor | null): DraftPlaces | undefined {
  if (!editor) return undefined
  const { chips } = editor
    .getEditorState()
    .read(() => $exportComposerMarkdownWithChips())
  return new Map([...chips].reverse().map(({ id, offset }) => [id, offset]))
}

/**
 * The chips in the order they stand in the draft, each with its place in
 * `text`, the trimmed draft a send carries (`lib/attachments/placement`),
 * measured where each chip sits in the editor. One it cannot place (inside a
 * code block, or the draft changed under the measure) goes last and without a
 * place, and its reference after the words.
 */
function chipsPlacedIn(
  editor: LexicalEditor | null,
  attachments: readonly Attachment[],
  text: string,
): Attachment[] {
  const bare = attachments.map(withoutPlace)
  if (!editor || bare.length === 0) return bare
  const measured = editor
    .getEditorState()
    .read(() => $exportComposerMarkdownWithChips())
  if (measured.text.trim() !== text) return bare
  const lead = measured.text.length - measured.text.trimStart().length
  // The first place of a chip that stands twice.
  const at = new Map(
    [...measured.chips]
      .reverse()
      .map(({ id, offset }) => [
        id,
        Math.min(Math.max(offset - lead, 0), text.length),
      ]),
  )
  return chipsInOrder(
    bare,
    measured.chips.map(({ id }) => id),
  ).map((a) => {
    const offset = at.get(a.id)
    return offset === undefined || text === '' ? a : { ...a, offset }
  })
}

/** `text` below what is in the draft, as it was given. */
function addToDraft(editor: LexicalEditor | null, text: string): void {
  editor?.update(
    () => {
      const paragraph = $createParagraphNode().append($createTextNode(text))
      const root = $getRoot()
      const last = root.getLastChild()
      // A line that holds only a file has no text either.
      const isBlank =
        last?.getTextContent().trim() === '' &&
        $attachmentIdsInDraft().size === 0
      if (last && isBlank) last.replace(paragraph)
      else root.append(paragraph)
      paragraph.selectEnd()
    },
    { discrete: true },
  )
}

export function Composer({
  model,
  modelOptions,
  catalogLoading,
  modelPickerOpenRequest,
  modelPickerOpenQuery,
  modelLocked,
  picksForQueued = false,
  lockedModel,
  permissionMode,
  permissionModeLocked,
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
  workingDirPending = false,
  workingDirNoProject,
  workingDir,
  showMemoryBank,
  memoryBank,
  onMemoryBankChange,
  agentOptions,
  workingDirLocked,
  workingDirError,
  defaultWorkingDir,
  worktreePicker,
  onModelChange,
  onWorkingDirChange,
  onThinkingLevelChange,
  onPermissionModeChange,
  onSubmit,
  slashCommands,
  onSubmitInBackground,
  newChat = false,
  onStop,
  onResume,
  resuming = false,
  stopping,
  isStreaming,
  queueWhileStreaming,
  followUp,
  blocked,
  submitBlocked,
  holdSubmit,
  dropHeldSubmit,
  insertsWait,
  dropHeld,
  onHeldDropped,
  onHeld,
  heldSends,
  claimDraftSend,
  onSentByHand,
  blockedPlaceholder = 'chat unavailable…',
  suggestion,
  idlePlaceholder = GENERIC_COMPOSER_PLACEHOLDER,
  inputLabel,
  autoFocus,
  externalInput = true,
  composerId: composerIdProp,
  sessionId,
  attachmentSessionId,
  keepsKeysOut = false,
  header,
  compact = false,
  initialContent,
  initialText,
  onTextChange,
  initialAttachments,
  storedDraft,
  cancelEditRequest,
  onAttachmentsChange,
  syncedAttachments,
  composerActions,
  agentPicker,
  harnessChoice,
  modelLockedReason,
  modelSwitching,
  harnessControls = ALL_HARNESS_CAPABILITIES,
  harness,
  modelProviders,
  showSuggestions = false,
  renderSuggestions,
  composerControls,
  projectControls,
  projectColor,
  folderRow = true,
  worktreeChoice,
  folderRequest,
  folderInRow = false,
  openInHeadline,
  functionEntries,
  searchFiles,
  mentionContext,
  chatTitle,
  onOpenFileMention,
  queuedForEdit,
  onEditQueued,
  onReserveQueued,
  onReleaseQueued,
  onAbandonQueued,
  onQueuedEditChange,
  onBrowseChange,
  editQueuedRequest,
}: ComposerProps) {
  const [attachments, setAttachmentsState] = useState<Attachment[]>(() =>
    (initialAttachments ?? []).map(withoutPlace),
  )
  // Ref mirror so handlers compute the next list synchronously (and report it
  // once) instead of reporting from inside a state updater, which StrictMode
  // runs twice.
  const attachmentsRef = useRef<Attachment[]>(attachments)
  const setAttachments = useCallback((next: Attachment[]) => {
    attachmentsRef.current = next
    setAttachmentsState(next)
  }, [])
  const [mobileSettingsOpen, setMobileSettingsOpen] = useState(false)
  const [settingsPage, setSettingsPage] = useState<'settings' | 'permissions'>(
    'settings',
  )
  const openMobileSettings = (page: 'settings' | 'permissions') => {
    setSettingsPage(page)
    setMobileSettingsOpen(true)
  }
  const mobileLayout = useMediaQuery(MOBILE_LAYOUT_QUERY)
  const sendKey = useSendKey()
  const workingDirShown = Boolean(
    (showWorkingDir || workingDirPending) && onWorkingDirChange,
  )
  const lexicalEditorRef = useRef<LexicalEditor | null>(null)
  // The draft a send waits for, as the editor writes it: an Enter held by
  // `holdSubmit`, or an insert that asked to be sent. A draft changed since
  // is the person's again, and only they send it.
  const pendingSubmitRef = useRef<PendingSubmit | null>(null)
  // How many of those that waited went, so that the next one is looked at.
  const [heldSent, setHeldSent] = useState(0)
  // Texts of pages that wait beside the draft.
  const ownHeldSendsRef = useRef<string[]>([])
  const heldSendsRef = heldSends ?? ownHeldSendsRef
  // They waited over a break while a queued message is edited here: they go
  // into the draft once the box is the draft's again, and never out by themselves.
  const heldForDraftRef = useRef(false)
  // The person's own send that waits, for the button to show it.
  const [waits, setWaits] = useState(false)
  const setPending = useCallback((next: PendingSubmit | null) => {
    pendingSubmitRef.current = next
    setWaits(next?.own === true)
  }, [])
  const textRef = useRef(initialContent ? '' : (initialText ?? ''))
  /* Boolean mirror of "the editor holds text": the action button swaps on
 the empty↔non-empty transition, and state updates for an unchanged
 boolean bail out — so plain typing still never re-renders the tree. */
  const [hasText, setHasText] = useState(
    () => textRef.current.trim().length > 0,
  )

  // One-shot mount initializer: seed the editor with the restored draft text.
  // Runs inside Lexical's initial-state update, so $-functions apply directly.
  // biome-ignore lint/correctness/useExhaustiveDependencies: mount-only initializer, matching LexicalShell's one-shot initialConfig semantics.
  const resolvedInitialContent = useMemo(() => {
    const chips = initialAttachments ?? []
    const seedText = initialContent
      ? initialContent
      : initialText
        ? // The draft was saved as composer markdown, so its lists and code
          // blocks come back as the blocks they were.
          () => $fillComposerMarkdown(initialText)
        : undefined
    if (chips.length === 0) return seedText
    // A message that could not be sent knows where its chips sat.
    if (initialText && chips.some((a) => a.offset !== undefined)) {
      return () => {
        $fillPromptWithChips(initialText, chips)
        // It leaves the caret in front. Without one, a composer that takes the
        // focus starts at the end, and one that doesn't leaves the focus alone.
        $setSelection(null)
      }
    }
    // Restored chips lead the draft: where they sat in the text is not
    // kept, and the head is where the eye looks for them.
    return (editor: LexicalEditor) => {
      seedText?.(editor)
      $insertAttachmentNodes(chips, 'start')
    }
  }, [])

  // The places were for this mount only: the text can change from here on.
  // Not again when a kept workspace comes back: the draft may hold files by
  // then that this box never had.
  const placesDropped = useRef(false)
  // biome-ignore lint/correctness/useExhaustiveDependencies: mount-only, like the initializer above.
  useEffect(() => {
    if (placesDropped.current) return
    placesDropped.current = true
    if (!initialAttachments?.some((a) => a.offset !== undefined)) return
    onAttachmentsChange?.(attachmentsRef.current, { reason: 'hydrate' })
  }, [])

  // ↑/↓ browse the queued messages for editing. `browseId` is the message the
  // editor currently holds (null = a live draft). Browsing into a message
  // reserves it with the host (it leaves the queue while it is edited);
  // browsing away unchanged releases it. The ref mirror gates `onTextChange`
  // synchronously: `setBrowse` runs before the loaded text echoes back
  // through the editor's change event, so browsed queue text is never
  // reported as the live draft.
  const [browseId, setBrowseId] = useState<string | null>(null)
  const browseIdRef = useRef<string | null>(null)
  // Bumped on every browse change, so a reservation answer is matched to the
  // browse that asked for it, not just to a row id a later ↑ may share.
  const browseTokenRef = useRef(0)
  // The browsed message's editor: `lexicalEditorRef` is empty by the time
  // this box is gone.
  const browsedEditorRef = useRef<LexicalEditor | null>(null)
  const setBrowse = useCallback(
    (id: string | null) => {
      browseTokenRef.current += 1
      browseIdRef.current = id
      setPending(null)
      setBrowseId(id)
      onBrowseChange?.(id)
    },
    [onBrowseChange, setPending],
  )

  const reportEditRef = useRef(() => {})
  reportEditRef.current = () => {
    const id = browseIdRef.current
    if (id === null) return
    const attachments = attachmentsRef.current
    onQueuedEditChange?.(id, { text: textRef.current, attachments })
  }

  // The draft that was in the editor when a queued message was opened. The
  // host keeps it too: nothing is reported while a queued message is here.
  const asideRef = useRef<ComposerDraft | null>(null)
  const storedDraftRef = useRef(storedDraft)
  storedDraftRef.current = storedDraft
  // A queued message has left the editor: back to the draft, which is not
  // reported as emptied, or a blank one.
  const returnToDraft = useCallback(() => {
    const { text, attachments: files } = draftToReturn(
      asideRef.current,
      storedDraftRef.current?.(),
    )
    asideRef.current = null
    setBrowse(null)
    textRef.current = text
    setHasText(text.trim().length > 0)
    setAttachments(files.map(withoutPlace))
    if (!text && files.length === 0) {
      clearEditor(lexicalEditorRef.current)
      return
    }
    lexicalEditorRef.current?.update(() => {
      $getRoot().clear()
      if (text && files.some((a) => a.offset !== undefined)) {
        $fillPromptWithChips(text, files)
      } else {
        $fillComposerMarkdown(text)
        if (files.length > 0) $insertAttachmentNodes(files, 'start')
      }
      $getRoot().getLastChild()?.selectEnd()
    })
    // An undo must not bring the queued message into the draft.
    lexicalEditorRef.current?.dispatchCommand(CLEAR_HISTORY_COMMAND, undefined)
  }, [setAttachments, setBrowse])

  // Unmounting mid-edit (another chat, a remount): a reserved message lives
  // only in this editor, so it goes to the host rather than vanish.
  const onAbandonQueuedRef = useRef(onAbandonQueued)
  onAbandonQueuedRef.current = onAbandonQueued
  const onEditQueuedRef = useRef(onEditQueued)
  onEditQueuedRef.current = onEditQueued
  useEffect(
    () => () => {
      const id = browseIdRef.current
      if (id === null) return
      const isEmpty =
        !textRef.current.trim() && attachmentsRef.current.length === 0
      // Emptied and sent, only the chat couldn't yet: it is to be removed.
      if (isEmpty && pendingSubmitRef.current?.own) {
        onEditQueuedRef.current?.(id, null)
        return
      }
      const text = textRef.current.trim()
      onAbandonQueuedRef.current?.(id, {
        text,
        attachments: chipsPlacedIn(
          browsedEditorRef.current,
          attachmentsRef.current,
          text,
        ),
      })
    },
    [],
  )
  // A send that waits is off when another box takes this one's place: the
  // draft is that one's then.
  const onHeldDroppedRef = useRef(onHeldDropped)
  onHeldDroppedRef.current = onHeldDropped
  useLayoutEffect(
    () => () => {
      // Of an edited message of the queue `onAbandonQueued` says it (above).
      if (pendingSubmitRef.current?.own && browseIdRef.current === null) {
        onHeldDroppedRef.current?.('replaced')
      }
      // Going to another workspace ends this too, and the box comes back: the
      // draft may be sent or changed there, and nobody would see this one go.
      setPending(null)
    },
    [setPending],
  )

  // The message being browsed left the queue without this composer sending
  // it: it drained into the chat. The host keeps a browsed message's row
  // until its edit settles, so leaving means delivered; what was changed in
  // it goes to the host first.
  useEffect(() => {
    if (browseId !== null && !queuedForEdit?.some((m) => m.id === browseId)) {
      onAbandonQueuedRef.current?.(
        browseId,
        {
          text: textRef.current.trim(),
          attachments: attachmentsRef.current,
        },
        true,
      )
      returnToDraft()
    }
  }, [queuedForEdit, browseId, returnToDraft])

  // Apply the pure ↑/↓ decision (see queue-history): load the chosen message
  // (returning its text for LexicalShell to insert) or return null to let the
  // arrow move the caret.
  const loadHistoryTarget = useCallback(
    // `changed`: `next` is not as the queue has it, but an edit opened again.
    (next: HistoryTarget, changed = false): string => {
      const target = next.id
      // Only a pristine message navigates (see queue-history: text and
      // chips), so leaving one means it is unchanged: it goes back to the
      // queue.
      if (browseId !== null && browseId !== target) onReleaseQueued?.(browseId)
      if (target === null) {
        // The shell loads what this returns; the draft's files go in after it.
        const draft = draftToReturn(
          asideRef.current,
          storedDraftRef.current?.(),
        )
        if (draft.text || draft.attachments.length > 0) {
          queueMicrotask(returnToDraft)
          return draft.text
        }
        asideRef.current = null
      } else if (browseId === null) {
        asideRef.current = {
          text: textRef.current,
          attachments: chipsPlacedIn(
            lexicalEditorRef.current,
            attachmentsRef.current,
            textRef.current.trim(),
          ),
        }
      }
      setBrowse(target)
      browsedEditorRef.current = lexicalEditorRef.current
      const browseToken = browseTokenRef.current
      setAttachments(next.attachments)
      textRef.current = next.text
      setHasText(next.text.trim().length > 0)
      // The shell loads the text when this returns; the chips go in after
      // it, each at its place, or at the head of a message without places.
      const chips = next.attachments
      if (chips.length > 0) {
        queueMicrotask(() => {
          lexicalEditorRef.current?.update(() => {
            if (next.text && chips.some((a) => a.offset !== undefined)) {
              $fillPromptWithChips(next.text, chips)
            } else {
              $insertAttachmentNodes(chips, 'start')
            }
            $getRoot().getLastChild()?.selectEnd()
          })
        })
      }
      if (target !== null && onReserveQueued) {
        void onReserveQueued(target).then((reserved) => {
          if (reserved || browseTokenRef.current !== browseToken) return
          // It already went to the agent: the copy here would only be sent a
          // second time. What was typed until the answer came is kept.
          const text = textRef.current.trim()
          const files = attachmentsRef.current
          const sameFiles =
            files.length === next.attachments.length &&
            files.every((file) =>
              next.attachments.some((other) => other.id === file.id),
            )
          if (changed || !sameFiles || text !== next.text.trim()) {
            const edit = { text, attachments: files }
            onAbandonQueuedRef.current?.(
              target,
              edit,
              ...(changed ? ([false, true] as const) : []),
            )
          }
          returnToDraft()
        })
      }
      return next.text
    },
    [
      browseId,
      setBrowse,
      setAttachments,
      onReserveQueued,
      onReleaseQueued,
      returnToDraft,
    ],
  )

  const handleHistoryNav = useCallback(
    (direction: 'up' | 'down'): string | null => {
      const result = nextHistoryTarget(
        queuedForEdit ?? [],
        browseId,
        textRef.current,
        direction,
        attachmentsRef.current,
      )
      if (result.kind === 'noop') return null
      return loadHistoryTarget(result.target)
    },
    [queuedForEdit, browseId, loadHistoryTarget],
  )

  // The queued strip's Edit: the same load as ↑, straight to that message. A
  // draft in progress is set aside until the message has left the editor.
  const lastEditRequestRef = useRef(editQueuedRequest?.nonce)
  useEffect(() => {
    if (!editQueuedRequest) return
    if (lastEditRequestRef.current === editQueuedRequest.nonce) return
    lastEditRequestRef.current = editQueuedRequest.nonce
    const editor = lexicalEditorRef.current
    if (!editor) return
    const result = queuedTargetFor(
      queuedForEdit ?? [],
      browseId,
      textRef.current,
      editQueuedRequest.id,
      attachmentsRef.current,
    )
    if (result.kind === 'load') {
      const { edit } = editQueuedRequest
      loadEditorText(
        editor,
        loadHistoryTarget({ ...result.target, ...edit }, edit !== undefined),
      )
      // Nor an undo the draft into the queued message.
      editor.dispatchCommand(CLEAR_HISTORY_COMMAND, undefined)
    }
    editor.focus()
  }, [editQueuedRequest, queuedForEdit, browseId, loadHistoryTarget])

  // The strip's Cancel: the message goes back as it was.
  const lastCancelRef = useRef(cancelEditRequest)
  useEffect(() => {
    if (lastCancelRef.current === cancelEditRequest) return
    lastCancelRef.current = cancelEditRequest
    const id = browseIdRef.current
    if (id === null) return
    onReleaseQueued?.(id)
    returnToDraft()
    lexicalEditorRef.current?.focus()
  }, [cancelEditRequest, onReleaseQueued, returnToDraft])

  // Every gesture-driven change goes through here so the host hears about it
  // exactly once, with its reason. Browsed queue chips are not the draft, so
  // the report is gated the same way `onTextChange` is.
  const updateAttachments = useCallback(
    (attached: Attachment[], change: DraftAttachmentChange) => {
      // Where a chip stands is in the text, and reported with it.
      const next = attached.map(withoutPlace)
      setAttachments(next)
      setPending(null)
      if (browseIdRef.current === null) onAttachmentsChange?.(next, change)
      else reportEditRef.current()
    },
    [setAttachments, onAttachmentsChange, setPending],
  )

  const shell = useRef<HTMLDivElement>(null)
  const pastedKeys = usePastedKeysInDraft({
    shell,
    sessionId,
    enabled: keepsKeysOut,
    draft: () => textRef.current,
    append: (text) => writeReference(lexicalEditorRef.current, text),
    insert: (text) => writeReference(lexicalEditorRef.current, text, true),
    // Like any other change: a send that waited is theirs to send again.
    onCaught: () => setPending(null),
  })
  const holdsSendRef = useRef(pastedKeys.holdsSend)
  holdsSendRef.current = pastedKeys.holdsSend
  // The narrowest panes keep the model picker in the settings sheet only: a
  // request to open it opens that.
  const pickerRequestRef = useRef(modelPickerOpenRequest)
  useEffect(() => {
    if (pickerRequestRef.current === modelPickerOpenRequest) return
    pickerRequestRef.current = modelPickerOpenRequest
    const pickers = [
      ...(shell.current?.querySelectorAll('.composer-mobile-model') ?? []),
    ]
    const hidden = pickers.some(
      (picker) => getComputedStyle(picker).display === 'none',
    )
    const toolbar = shell.current?.querySelector('.composer-mobile-toolbar')
    if (hidden && toolbar && getComputedStyle(toolbar).display !== 'none') {
      setMobileSettingsOpen(true)
    }
  }, [modelPickerOpenRequest])

  const inputDisabled = blocked || (isStreaming && !queueWhileStreaming)
  const connectionGone = useConnectionGone()
  const submitDisabled = inputDisabled || submitBlocked || connectionGone
  // Turn options are frozen on the running turn; changing them mid-stream
  // would silently not apply, so the pickers stay locked while streaming.
  // Without a connection a pick would be undone on return.
  const optionsDisabled = isStreaming || blocked || connectionGone
  // Unless messages wait that run on what is picked now.
  const pickDisabled = (isStreaming && !picksForQueued) || blocked || connectionGone
  // With harnesses to look at the picker opens during a turn too, and says
  // why nothing in it can be changed.
  const modelPaused =
    isStreaming && !picksForQueued && !blocked && !connectionGone && harnessChoice
      ? 'Wait for the current turn to finish.'
      : null

  // The list of models still loads: there is one to send with in a moment.
  const modelToCome = !model && Boolean(catalogLoading)
  // The Enter that waits for it, as in `pendingSubmitRef`, which can hold
  // other sends as well.
  const [waitsForModel, setWaitsForModel] = useState<PendingSubmit | null>(null)
  const giveUpOnModelRef = useRef(false)
  // Before the effects that send: a send that is off must not go out in the
  // same moment the chat can send again.
  const dropped = useRef(dropHeld)
  useEffect(() => {
    const failed = dropped.current !== dropHeld
    dropped.current = dropHeld
    if (failed) {
      if (!pendingSubmitRef.current && !heldSendsRef.current.length) return
    } else if (
      !pendingSubmitRef.current?.own ||
      !submitDisabled ||
      holdSubmit
    ) {
      return
    }
    setPending(null)
    onHeldDropped?.(failed ? 'failed' : 'blocked')
  }, [
    dropHeld,
    submitDisabled,
    holdSubmit,
    onHeldDropped,
    setPending,
    heldSendsRef,
  ])

  const sendDraft = useCallback(
    (opposite: boolean, to: SendTo = 'here') => {
      if (to === 'new' && browseId !== null) return
      if (holdsSendRef.current()) return
      // An edit goes back to the queue, which has its model.
      const wait = modelToCome && browseId === null && !giveUpOnModelRef.current
      if (submitDisabled || wait) {
        // A block that ends by itself, like a chat still loading or the models
        // still being read: the send is held and goes the moment it can (the
        // pending-send effect below), its text left in the editor until then.
        if (
          (holdSubmit || !submitDisabled) &&
          (browseId !== null || textRef.current.trim() || attachments.length > 0)
        ) {
          // Not `textRef`: a restored draft can be spelled otherwise.
          const text =
            lexicalEditorRef.current?.read(() => $exportComposerMarkdown()) ??
            textRef.current
          // Pressed again on the same words, it waits no longer for that.
          const before = pendingSubmitRef.current
          if (before?.own && before.text === text) return
          const pending: PendingSubmit = {
            text,
            own: true,
            behind: heldSendsRef.current.length,
            opposite,
            to,
            folder: browseId === null ? (workingDir ?? null) : null,
            since: Date.now(),
          }
          setPending(pending)
          if (wait) setWaitsForModel(pending)
          onHeld?.()
        }
        return
      }
      setPending(null)
      const text = textRef.current.trim()
      const empty = !text && attachments.length === 0
      // Each chip carries where it sits in the words, so the message keeps it.
      const placed = chipsPlacedIn(lexicalEditorRef.current, attachments, text)
      // Editing a queued message: send the edit (or remove the message when
      // emptied) through the host, not as a fresh send. A blank live composer
      // is a no-op.
      if (browseId !== null) {
        onEditQueued?.(browseId, empty ? null : { text, attachments: placed })
        returnToDraft()
        return
      }
      if (empty) return
      // Where the words are now: the sent bubble forms out of this spot
      // (composer-handoff). The first block of the draft is the measure, so
      // a long draft starts from its first line, not its whole box.
      const words = shell.current?.querySelector<HTMLElement>(
        '.composer-editor > :first-child',
      )
      const rect = words?.getBoundingClientRect()
      stageComposerHandoff(
        rect && rect.width > 0
          ? {
              left: rect.left,
              top: rect.top,
              width: rect.width,
              height: rect.height,
            }
          : null,
      )
      const payload = {
        text,
        attachments: placed,
        ...(opposite ? { opposite } : {}),
      }
      if (to !== 'here' && onSubmitInBackground) onSubmitInBackground(payload, to)
      else onSubmit(payload)
      textRef.current = ''
      setHasText(false)
      // The submitted text is no longer a draft; report the clear even if the
      // editor-clear update below is tag-filtered by the change plugin.
      onTextChange?.('')
      // Same for the chips — and say WHY they went, so the draft store does not
      // mistake a send for the user throwing them away.
      updateAttachments([], { reason: 'submit' })
      clearEditor(lexicalEditorRef.current)
    },
    [
      submitDisabled,
      modelToCome,
      holdSubmit,
      onHeld,
      heldSendsRef,
      attachments,
      onSubmit,
      onSubmitInBackground,
      browseId,
      onEditQueued,
      returnToDraft,
      onTextChange,
      updateAttachments,
      workingDir,
      setPending,
    ],
  )
  const handleSubmit = useCallback(() => sendDraft(false), [sendDraft])
  const submitOpposite = useCallback(() => sendDraft(true), [sendDraft])
  // Whether the person wrote in this box, or the page alone put words there.
  const typedRef = useRef(false)
  useEffect(() => {
    const box = shell.current
    if (!box) return
    const typed = (event: Event) => {
      const kind = event instanceof InputEvent ? event.inputType : 'paste'
      if (/^(paste|insert(?!Paragraph|LineBreak))/.test(kind))
        typedRef.current = true
    }
    box.addEventListener('beforeinput', typed, true)
    box.addEventListener('paste', typed, true)
    return () => {
      box.removeEventListener('beforeinput', typed, true)
      box.removeEventListener('paste', typed, true)
    }
  }, [])

  /** Enter and the button: the person's own hand, unlike the sends below. */
  const submitByHand = useCallback(
    (to: SendTo) => {
      const text = textRef.current.trim()
      // One that waits goes out by itself, so it counts now.
      if (text && browseId === null && (!submitDisabled || holdSubmit)) {
        onSentByHand?.({
          text,
          typed: typedRef.current,
          withFiles: attachments.length > 0,
        })
        typedRef.current = false
      }
      sendDraft(false, to)
    },
    [
      browseId,
      submitDisabled,
      holdSubmit,
      onSentByHand,
      sendDraft,
      attachments.length,
    ],
  )
  const sendByHand = useCallback(() => submitByHand('here'), [submitByHand])
  const background = useMemo(
    () =>
      onSubmitInBackground ? { newChat, submit: submitByHand } : undefined,
    [onSubmitInBackground, newChat, submitByHand],
  )

  // A draft whose send was decided before the chat opened goes the moment
  // the composer can send it — with a model, or the send would be refused
  // after the editor was already cleared. The editor reports no change for
  // its seeded text, so a different text means the user edited the draft
  // meanwhile: it is theirs to send.
  useEffect(() => {
    if (submitDisabled || !model) return
    const decided = claimDraftSend?.()
    if (decided?.trim() && decided === textRef.current) handleSubmit()
  }, [submitDisabled, model, claimDraftSend, handleSubmit])

  // Files over the size limit never become chips: they would only fail at
  // send, after the message is in the transcript. What was turned away, and
  // why, shows at the top of the card until the next attach or a dismiss.
  const [attachNotice, setAttachNotice] = useState<string | null>(null)
  const addChips = useCallback(
    (fit: Attachment[], placement: AttachmentPlacement = 'caret') => {
      if (fit.length === 0) return
      const next = withOwnNames(fit, attachmentsRef.current)
      updateAttachments([...attachmentsRef.current, ...next], {
        reason: 'attach',
      })
      // The chips go into the draft where the caret is (the toolbar's
      // pointerdown is cancelled, so it is still there), or at its end.
      // A file that arrives under a window over the chat leaves the caret there.
      const inWindow =
        document.activeElement?.closest('[role="dialog"]') != null
      lexicalEditorRef.current?.update(
        () => {
          $insertAttachmentNodes(next, placement)
        },
        inWindow ? { tag: SKIP_DOM_SELECTION_TAG } : undefined,
      )
    },
    [updateAttachments],
  )
  const handleAttach = useCallback(
    (picked: Attachment[], placement?: AttachmentPlacement) => {
      if (picked.length === 0) return
      const { fit, notice } = splitOversized(picked)
      setAttachNotice(notice)
      addChips(fit, placement)
    },
    [addChips],
  )

  // The chips in the editor and the list here are one thing seen twice.
  // A chip the editor loses (Backspace on it, its X, a cut) leaves the list;
  // one it gets back (undo, paste) returns from the graveyard with its
  // bytes; a chip pasted in from somewhere else, which the list never knew,
  // is a stray and goes. Clearing on send destroys nodes for chips already
  // reported as sent, which the list no longer holds, so nothing fires.
  const graveyardRef = useRef(new Map<string, Attachment>())
  // Chips a positioned paste put into the words before their bytes came:
  // not strays, but not in the list yet either (see the paste below).
  const pendingPasteRef = useRef(new Set<string>())
  const updateAttachmentsRef = useRef(updateAttachments)
  updateAttachmentsRef.current = updateAttachments
  useEffect(() => {
    const editor = lexicalEditorRef.current
    if (!editor) return
    return editor.registerMutationListener(
      AttachmentNode,
      (mutations, { prevEditorState }) => {
        const removed: string[] = []
        const created: Array<{ key: string; id: string }> = []
        const state = editor.getEditorState()
        for (const [key, kind] of mutations) {
          if (kind === 'destroyed') {
            const id = attachmentIdOf(prevEditorState, key)
            if (id) removed.push(id)
          } else if (kind === 'created') {
            const id = attachmentIdOf(state, key)
            if (id) created.push({ key, id })
          }
        }
        const createdIds = new Set(created.map((entry) => entry.id))
        let next = attachmentsRef.current
        let dropped = false
        for (const id of removed) {
          if (createdIds.has(id)) continue
          const chip = next.find((a) => a.id === id)
          if (!chip) continue
          // Leaving the draft releases its stored copy. A queued message's
          // files are not released: they keep theirs.
          graveyardRef.current.set(
            id,
            browseIdRef.current === null ? restoredDraftAttachment(chip) : chip,
          )
          next = next.filter((a) => a.id !== id)
          dropped = true
        }
        if (dropped) updateAttachmentsRef.current(next, { reason: 'remove' })
        const restored: Attachment[] = []
        const strays: string[] = []
        for (const { key, id } of created) {
          if (
            next.some((a) => a.id === id) ||
            restored.some((a) => a.id === id)
          ) {
            continue
          }
          const chip = graveyardRef.current.get(id)
          if (chip) {
            graveyardRef.current.delete(id)
            // One of a queued message that comes back to the draft is new there.
            // A queued message's files are not released: they keep theirs.
            restored.push(
              browseIdRef.current === null
                ? restoredDraftAttachment(chip)
                : chip,
            )
          } else if (!pendingPasteRef.current.has(id)) {
            strays.push(key)
          }
        }
        if (restored.length > 0) {
          updateAttachmentsRef.current(
            [...next, ...withOwnNames(restored, next)],
            { reason: 'attach' },
          )
        }
        if (strays.length > 0) {
          editor.update(() => {
            for (const key of strays) $getNodeByKey(key)?.remove()
          })
        }
      },
      { skipInitialization: true },
    )
  }, [])

  // Ids and bytes learned about chips after they were attached (see the
  // prop). Merging by id keeps the composer's list authoritative: a chip the
  // user removed in the meantime is simply not there to patch.
  useEffect(() => {
    if (!syncedAttachments) return
    const next = mergeSyncedAttachments(
      attachmentsRef.current,
      syncedAttachments,
    )
    if (next !== attachmentsRef.current) setAttachments(next)
  }, [syncedAttachments, setAttachments])

  // A prompt copied or cut from the draft takes its chips along: the words
  // go as Lexical writes them, and the chips in the selection go beside
  // them as a prompt entry (`lib/attachments/prompt-clipboard`), each with
  // its place in those words. Pasting one — from here, another chat, or a
  // sent message's Copy — writes the words at the caret with a fresh chip
  // for each file where it sat in them; the chips show once their bytes
  // are back. An entry without places attaches the files as before and
  // leaves the words to ComposerPastePlugin. CRITICAL and never claiming
  // the copy, so Lexical's own handling still runs after.
  const attachmentSessionIdRef = useRef(attachmentSessionId)
  attachmentSessionIdRef.current = attachmentSessionId
  const inputDisabledRef = useRef(inputDisabled)
  inputDisabledRef.current = inputDisabled
  const handleAttachRef = useRef(handleAttach)
  handleAttachRef.current = handleAttach
  useEffect(() => {
    const editor = lexicalEditorRef.current
    if (!editor) return
    const onCopy = (event: ClipboardEvent | KeyboardEvent | null) => {
      if (!(event instanceof ClipboardEvent) || !event.clipboardData) {
        return false
      }
      const selection = $getSelection()
      const nodes =
        $isRangeSelection(selection) || $isNodeSelection(selection)
          ? selection.getNodes()
          : []
      const ids = new Set(
        nodes.filter($isAttachmentNode).map((node) => node.getId()),
      )
      const offsets = $isRangeSelection(selection)
        ? $chipOffsetsInSelection(selection)
        : null
      const chips = attachmentsRef.current
        .filter((a) => ids.has(a.id))
        .map((a) => {
          const offset = offsets?.get(a.id)
          return offset === undefined
            ? withoutPlace(a)
            : { ...withoutPlace(a), offset }
        })
      const payload = promptClipboardPayload(
        chips,
        attachmentSessionIdRef.current,
      )
      if (payload) writePromptClipboard(event.clipboardData, payload)
      return false
    }
    const onPaste = (event: ClipboardEvent | InputEvent | KeyboardEvent) => {
      if (!(event instanceof ClipboardEvent)) return false
      const payload = readPromptClipboard(event.clipboardData)
      if (!payload || inputDisabledRef.current) return false
      const words = event.clipboardData?.getData('text/plain') ?? ''
      if (words && hasPromptOffsets(payload) && pastePlaced(payload, words)) {
        event.preventDefault()
        return true
      }
      // Into an empty draft the chips lead, as they sat above the words of
      // the message they came from; into a draft in progress, at the caret.
      const placement: AttachmentPlacement =
        textRef.current.trim() === '' && attachmentsRef.current.length === 0
          ? 'start'
          : 'caret'
      void attachmentsFromPromptClipboard(payload).then((chips) => {
        handleAttachRef.current(chips, placement)
      })
      // Chips alone carry no words: claim the paste, or Lexical would paste
      // copies of the chip nodes themselves.
      if (!event.clipboardData?.getData('text/plain')) {
        event.preventDefault()
        return true
      }
      return false
    }
    // The words go in now with a chip at each file's place, drawn once the
    // file is back (`settlePasted`); a caret in a code block, or none,
    // leaves the paste to the path above.
    const pastePlaced = (payload: PromptClipboardPayload, words: string) => {
      const ids = payload.attachments.map(() => uid())
      for (const id of ids) pendingPasteRef.current.add(id)
      const placed = $insertPromptWithChips(
        promptPieces(
          words,
          payload.attachments.map((a) => a.offset),
        ),
        (index) => ({
          id: ids[index],
          name: payload.attachments[index].name,
          type: payload.attachments[index].type,
        }),
      )
      if (!placed) {
        for (const id of ids) pendingPasteRef.current.delete(id)
        return false
      }
      void promptClipboardEntries(payload).then((found) =>
        settlePasted(ids, found),
      )
      return true
    }
    // Each pasted chip whose file came back joins the list under its id, if
    // it is still in the words; one whose file is gone leaves them.
    const settlePasted = (
      ids: readonly string[],
      found: ReadonlyArray<Attachment | null>,
    ) => {
      let present = new Set<string>()
      editor.update(() => {
        present = $attachmentIdsInDraft()
        const lost = new Set(ids.filter((_, i) => !found[i]))
        if (lost.size === 0) return
        const remove = (node: LexicalNode) => {
          if ($isAttachmentNode(node)) {
            if (lost.has(node.getId())) node.remove()
          } else if ($isElementNode(node)) {
            node.getChildren().forEach(remove)
          }
        }
        remove($getRoot())
      })
      for (const id of ids) pendingPasteRef.current.delete(id)
      const back = ids.flatMap((id, i) => {
        const chip = found[i]
        return chip && present.has(id) ? [{ ...chip, id }] : []
      })
      if (back.length === 0) return
      const kept = attachmentsRef.current
      updateAttachmentsRef.current([...kept, ...withOwnNames(back, kept)], {
        reason: 'attach',
      })
    }
    return mergeRegister(
      editor.registerCommand(COPY_COMMAND, onCopy, COMMAND_PRIORITY_CRITICAL),
      editor.registerCommand(CUT_COMMAND, onCopy, COMMAND_PRIORITY_CRITICAL),
      editor.registerCommand(PASTE_COMMAND, onPaste, COMMAND_PRIORITY_CRITICAL),
    )
  }, [])

  const attachFiles = useCallback(
    async (files: File[], folders: readonly string[] = []) => {
      const { fit, notice } = splitOversized(files)
      // Before the files are read: one that takes long would come back to a
      // notice about what was dropped since.
      const said = [notice, foldersNotice(folders)].filter(Boolean).join(' ')
      setAttachNotice(said || null)
      if (fit.length > 0) addChips(await attachmentsFromFiles(fit))
    },
    [addChips],
  )
  const generatedComposerId = useId()
  const composerId = composerIdProp ?? generatedComposerId
  // Mounted, but in a tab behind another: `inert` keeps it out of reach.
  const isHidden = useCallback(
    () => Boolean(shell.current?.closest('[inert]')),
    [],
  )
  // One of the chats outside text can be handed to while it is mounted.
  useEffect(
    () =>
      externalInput
        ? registerComposer(composerId, sessionId, isHidden)
        : undefined,
    [composerId, externalInput, sessionId, isHidden],
  )
  useEffect(
    () =>
      externalInput
        ? onComposerAttach((files) => {
            if (areAttachments(files)) handleAttach(files)
            else void attachFiles(files)
          }, composerId)
        : undefined,
    [attachFiles, handleAttach, externalInput, composerId],
  )
  // Files dropped on the chat's row in the list, before the chat was open. Not
  // for one nobody sees: the chat is opening somewhere else for them.
  useEffect(() => {
    if (externalInput && sessionId && !isHidden())
      void attachFiles(claimHeldFiles(sessionId))
  }, [attachFiles, externalInput, sessionId, isHidden])

  // An insert that asked to be sent goes out on its own, past the editor: it
  // is nobody's draft. While the composer cannot send, it waits in an empty
  // editor, where the person sees it, or beside the draft they are writing.
  // Behind a message that is on its way it always waits beside the draft.
  const insertsWaitRef = useRef(insertsWait)
  insertsWaitRef.current = insertsWait
  const sendNowRef = useRef<((text: string) => void) | null>(null)
  sendNowRef.current =
    submitDisabled || !model
      ? null
      : (text) => onSubmit({ text, attachments: [] })
  useEffect(() => {
    if (!externalInput) return
    return onComposerInsert(({ text, submit }) => {
      if (!submit) return
      if (isConnectionGone()) {
        if (browseIdRef.current === null) {
          addToDraft(lexicalEditorRef.current, text)
        } else {
          heldSendsRef.current.push(text)
          heldForDraftRef.current = true
        }
        return
      }
      if (sendNowRef.current) {
        sendNowRef.current(text)
        return
      }
      const editor = lexicalEditorRef.current
      const drafting =
        browseIdRef.current !== null ||
        attachmentsRef.current.length > 0 ||
        editor?.read(
          () =>
            $exportComposerMarkdown().trim() !== '' ||
            $attachmentIdsInDraft().size > 0,
        )
      // One waits beside the draft already: this one goes after it.
      const behind = insertsWaitRef.current || heldSendsRef.current.length > 0
      if (!editor || drafting || behind) {
        heldSendsRef.current.push(text)
        return
      }
      editor.update(
        () => {
          // As text, not read as markdown: it goes out as it was given.
          const paragraph = $createParagraphNode()
          $getRoot()
            .clear()
            .append(paragraph.append($createTextNode(text)))
          paragraph.selectEnd()
        },
        { discrete: true },
      )
      setPending({
        text: editor.read(() => $exportComposerMarkdown()),
        own: false,
      })
    }, composerId)
  }, [externalInput, composerId, heldSendsRef, setPending])
  // Nothing that waits here goes out by itself after a break: the chat may have
  // gone on elsewhere. It stays in the box, and the person sends it.
  useEffect(() => {
    if (!connectionGone) return
    setPending(null)
    claimDraftSend?.()
    if (browseIdRef.current !== null) {
      heldForDraftRef.current = heldSendsRef.current.length > 0
      return
    }
    for (const text of heldSendsRef.current.splice(0))
      addToDraft(lexicalEditorRef.current, text)
  }, [connectionGone, claimDraftSend, heldSendsRef, setPending])
  useEffect(() => {
    if (browseId !== null || !heldForDraftRef.current) return
    heldForDraftRef.current = false
    for (const text of heldSendsRef.current.splice(0))
      addToDraft(lexicalEditorRef.current, text)
  }, [browseId, heldSendsRef])
  // No model came for the Enter that waits: it goes the usual way, which says
  // so. Not at once after the list has loaded, as the chat takes its model a
  // moment later; and a list that never loads is not waited for forever.
  const handleSubmitRef = useRef(handleSubmit)
  handleSubmitRef.current = handleSubmit
  useEffect(() => {
    if (waitsForModel === null || submitDisabled) return
    if (model) {
      setWaitsForModel(null)
      return
    }
    const timer = setTimeout(
      () => {
        setWaitsForModel(null)
        if (pendingSubmitRef.current !== waitsForModel) return
        giveUpOnModelRef.current = true
        handleSubmitRef.current()
        giveUpOnModelRef.current = false
      },
      catalogLoading
        ? Math.max(
            NO_MODEL_AFTER_MS,
            MODELS_LOAD_WITHIN_MS -
              (Date.now() - (waitsForModel.since ?? Date.now())),
          )
        : NO_MODEL_AFTER_MS,
    )
    return () => clearTimeout(timer)
  }, [waitsForModel, submitDisabled, model, catalogLoading])
  // A send that arrived while the composer could not send (a chat pane just
  // opened again, its session still loading; an Enter held by `holdSubmit`)
  // goes the moment it can.
  const droppedRef = useRef(dropHeldSubmit)
  // biome-ignore lint/correctness/useExhaustiveDependencies: heldSent brings the next one's turn.
  useEffect(() => {
    const waiting = pendingSubmitRef.current
    const folder = waiting?.folder ?? null
    const moved = folder !== null && folder !== (workingDir ?? null)
    if (moved || droppedRef.current !== dropHeldSubmit) {
      droppedRef.current = dropHeldSubmit
      setPending(null)
      if (moved && waiting?.own) onHeldDroppedRef.current?.('blocked')
    }
    if (submitDisabled) return
    const pending = pendingSubmitRef.current
    const behind = pending?.behind ?? 0
    const text =
      model && !heldForDraftRef.current && (pending === null || behind > 0)
        ? heldSendsRef.current.shift()
        : undefined
    if (text !== undefined) {
      if (pending) setPending({ ...pending, behind: behind - 1 })
      onSubmit({ text, attachments: [] })
    } else if (pending !== null && (model || (pending.own && pending !== waitsForModel))) {
      // Without a model the person's own goes too: the chat says what is
      // missing, as for any Enter then.
      setPending(null)
      sendDraft(pending.opposite === true, pending.to)
    } else return
    // One at a time: a message with files keeps the chat from sending until they
    // are ready, and the next one would overtake it.
    setHeldSent((count) => count + 1)
  }, [
    heldSent,
    dropHeldSubmit,
    workingDir,
    submitDisabled,
    model,
    waitsForModel,
    onSubmit,
    sendDraft,
    heldSendsRef,
    setPending,
  ])

  const dormant = hasText || attachments.length > 0
  const fillFromSuggestion = (prompt: string) => {
    if (textRef.current.trim()) return
    // What was typed before is gone: these words are the page's.
    typedRef.current = false
    const target = lexicalEditorRef.current
    // Commit the content before focus adds a history-merge tag,
    // which the editor's draft-change listener deliberately skips.
    target?.update(
      () => {
        $fillComposerMarkdown(prompt)
        $getRoot().getLastChild()?.selectEnd()
      },
      { discrete: true },
    )
    target?.focus()
  }
  useNextPromptKeys(shell, suggestion, fillFromSuggestion)
  const suggestionRoom = useSuggestionRoom(suggestion, !dormant)

  // The drop zone is the whole chat pane, claimed in the capture phase — see
  // `use-file-drop`. A drop onto the transcript, where people actually let go
  // of a screenshot, lands here too, and the editor never gets to eat it.
  // The typeahead menus take the card's width and hang above it.
  const card = useRef<HTMLDivElement>(null)
  const dragging = useFileDrop({
    anchorRef: shell,
    disabled: Boolean(inputDisabled),
    onFiles: (files, folders) => void attachFiles(files, folders),
    ...mentionDroppedChat({
      sessionId,
      chatTitle,
      mention: (provider, id) => {
        const editor = lexicalEditorRef.current
        editor?.update(() => $insertWorkerMention(provider, id))
        editor?.focus()
      },
    }),
  })

  const attachmentsContext = useMemo(
    () => ({ byId: new Map(attachments.map((a) => [a.id, a])) }),
    [attachments],
  )

  // ⌘⇧/ steps the effort to the next level the model offers, wrapping. ⌃⇧.
  // and ⌃⇧, go one level up and down, round at the ends too.
  const selectedOption = modelOptions.find((option) => option.id === model)
  const takesEffort = harnessControls.model && harnessControls.effort
  const permissionModeDecides =
    showPermissionMode &&
    (!agentOptions ||
      agentOptions.view.modeFollows ||
      requestsRule(agentOptions.view) === null)
  const modelFixed = Boolean(
    modelLocked || modelSwitching || lockedModel || modelLockedReason,
  )
  const changeEffort = useCallback(
    (step?: 1 | -1) => {
      if (!takesEffort || pickDisabled || modelFixed) return
      const next = step
        ? steppedEffort(selectedOption, thinkingLevel, step)
        : nextEffort(selectedOption, thinkingLevel)
      if (next) onThinkingLevelChange(next)
    },
    [
      takesEffort,
      pickDisabled,
      modelFixed,
      selectedOption,
      thinkingLevel,
      onThinkingLevelChange,
    ],
  )

  // Listened for on the shell, so the chord works from the editor and from
  // any picker inside the card alike.
  const changeEffortRef = useRef(changeEffort)
  changeEffortRef.current = changeEffort
  // ⌘⇧E flips Fast on a model that offers it (the Fast row names the chord).
  // True when it did: only then does the chord claim the key.
  const toggleFast = (): boolean => {
    if (pickDisabled || modelFixed) return false
    const next = toggledFast(selectedOption, {
      speed: speed ?? DEFAULT_SPEED,
      modelOptions: modelOptionChoices,
    })
    if (!next) return false
    const change = 'speed' in next ? onSpeedChange : onModelOptionsChange
    if (!change) return false
    if ('speed' in next) onSpeedChange?.(next.speed)
    else onModelOptionsChange?.(next.modelOptions)
    return true
  }
  const toggleFastRef = useRef(toggleFast)
  toggleFastRef.current = toggleFast
  // These chords reach the whole chat pane, not just the editor: pressed with
  // the transcript focused (a click in the message area focuses the pane) they
  // still apply. In a split each pane answers only for itself; a composer
  // outside a workspace pane (an aside) keeps to its own card. The model menu
  // renders outside the pane and answers ⌘⇧E itself (ModelPicker).
  useEffect(() => {
    const node = shell.current
    if (!node) return
    const scope =
      node.closest<HTMLElement>(
        '[data-pane-tab-id], [data-workspace-pane-id]',
      ) ?? node
    const onKeyDown = (event: KeyboardEvent) => {
      if (!(event.target instanceof Node) || !scope.contains(event.target))
        return
      if (bindingMatchesEvent(TOGGLE_FAST_BINDING, event)) {
        if (toggleFastRef.current()) event.preventDefault()
        return
      }
      const step = effortStep(event)
      if (step) {
        // Another field in the pane keeps its keys; so does a terminal.
        if (!node.contains(event.target) && isTyping(event.target)) return
        event.preventDefault()
        // A held key is one step.
        if (!event.repeat) changeEffortRef.current(step)
        return
      }
      if (!bindingMatchesEvent(CYCLE_EFFORT_BINDING, event)) return
      event.preventDefault()
      changeEffortRef.current()
    }
    document.addEventListener('keydown', onKeyDown)
    return () => document.removeEventListener('keydown', onKeyDown)
  }, [])

  const reduceMotion = useReducedMotion()
  const nothingWritten =
    !hasText && attachments.length === 0 && browseId === null
  const resumable = !!onResume && !isStreaming && !blocked
  const showResume = resumable && nothingWritten
  const sendLabel = !isStreaming
    ? 'Send message'
    : followUp === 'steer'
      ? 'Send into the running turn'
      : 'Queue message'
  const { stopClicked, isForStop } = useStopLanded({
    running: !!isStreaming,
    resumable,
    hasText: hasText || attachments.length > 0,
  })
  const renderActionButton = () =>
    isStreaming &&
    // What can't go into the queue either leaves the button to Stop.
    !(
      queueWhileStreaming &&
      !submitBlocked &&
      (hasText || attachments.length > 0)
    ) ? (
      <Tooltip>
        <TooltipTrigger
          render={
            <MotionPressable
              initial="rest"
              animate="rest"
              whileHover={reduceMotion ? undefined : 'hover'}
              whileTap={reduceMotion ? undefined : 'pressed'}
              variants={actionPressVariants}
              transition={actionPressSpring}
              onClick={(event) => {
                if (isForSend(event, sessionId)) return
                stopClicked()
                onStop?.()
              }}
              disabled={stopping}
              aria-label={stopping ? 'stopping' : 'stop generating'}
              data-iii-must-show="stop"
              className={cn(actionButtonClass, actionReadyClass)}
            >
              {stopping ? (
                <Loader2 aria-hidden className="size-4 shrink-0 animate-spin" />
              ) : (
                <Square aria-hidden className="size-4 shrink-0 fill-current" />
              )}
            </MotionPressable>
          }
        />
        <TooltipContent side="top">
          {stopping ? 'Stopping' : 'Stop generating'}
        </TooltipContent>
      </Tooltip>
    ) : (
      <Tooltip>
        <TooltipTrigger
          render={
            <MotionPressable
              initial="rest"
              animate="rest"
              whileHover={reduceMotion ? undefined : 'hover'}
              whileTap={reduceMotion ? undefined : 'pressed'}
              variants={actionPressVariants}
              transition={actionPressSpring}
              onClick={(event) => {
                if (isForStop(showResume)) return
                // Resume starts the agent as Send does.
                sendClicked(event, sessionId)
                if (showResume) onResume?.()
                else if (followUp && (event.metaKey || event.ctrlKey)) submitOpposite()
                else sendByHand()
              }}
              // A click is held as an Enter is.
              disabled={
                connectionGone ||
                (submitDisabled &&
                  (inputDisabled || !holdSubmit || showResume)) ||
                (resuming && nothingWritten)
              }
              aria-busy={resuming || waits || undefined}
              aria-label={
                waits
                  ? 'waiting to send'
                  : showResume
                    ? 'resume'
                    : isStreaming
                      ? followUp === 'steer'
                        ? 'steer message'
                        : 'queue message'
                      : 'send message'
              }
              className={cn(
                actionButtonClass,
                showResume || hasText || attachments.length > 0
                  ? actionReadyClass
                  : actionIdleClass,
              )}
            >
              {waits || (resuming && nothingWritten) ? (
                <Loader2 aria-hidden className="size-4 shrink-0 animate-spin" />
              ) : showResume ? (
                <ResumeGlyph />
              ) : (
                <SendGlyph />
              )}
            </MotionPressable>
          }
        />
        <TooltipContent side="top">
          {waits
            ? WAITS_TO_SEND
            : showResume
              ? 'Resume'
              : `${sendLabel} · ${sendShortcutLabel(sendBinding(sendKey))}`}
          {!waits && !showResume && followUp ? (
            <span className="block text-ink-faint">
              {followUp === 'steer' ? 'Queue it' : 'Steer'} ·{' '}
              {sendShortcutLabel(oppositeBinding(sendKey))}
            </span>
          ) : null}
        </TooltipContent>
      </Tooltip>
    )

  const renderModelPicker = (layout: 'narrow' | 'wide') => (
    <ComposerModelPicker
      layout={layout}
      capabilities={harnessControls}
      disabled={pickDisabled && !modelPaused}
      pausedReason={modelPaused}
      selected={model}
      options={modelOptions}
      harness={harness}
      harnesses={harnessChoice}
      lockedReason={modelLockedReason}
      switching={modelSwitching}
      loading={catalogLoading}
      providers={modelProviders}
      openRequest={modelPickerOpenRequest}
      openQuery={modelPickerOpenQuery}
      locked={!!modelLocked}
      fixed={lockedModel}
      onSelect={onModelChange}
      thinkingLevel={thinkingLevel}
      onThinkingLevelChange={onThinkingLevelChange}
      speed={speed}
      onSpeedChange={onSpeedChange}
      modelOptions={modelOptionChoices}
      onModelOptionsChange={onModelOptionsChange}
      optionsError={modelOptionsError}
    />
  )

  const editor = (
    <ComposerAttachmentsContext.Provider value={attachmentsContext}>
      <LexicalShell
        lexicalEditorRef={lexicalEditorRef}
        ariaLabel={inputLabel}
        onChange={(text) => {
          textRef.current = text
          setHasText(text.trim().length > 0)
          // Emptied again: what comes next can be the page's.
          if (!text.trim()) typedRef.current = false
          if (browseIdRef.current === null) {
            // A pasted chip stands there before its file is back.
            const chips =
              attachmentsRef.current.length + pendingPasteRef.current.size
            onTextChange?.(
              text,
              chips > 0 ? chipPlaces(lexicalEditorRef.current) : undefined,
            )
          } else reportEditRef.current()
          if (pendingSubmitRef.current?.text !== text) setPending(null)
        }}
        onSubmit={sendByHand}
        background={background}
        onSubmitOpposite={followUp ? submitOpposite : undefined}
        placeholder={
          blocked
            ? blockedPlaceholder
            : isStreaming
              ? queueWhileStreaming
                ? 'Queue a message…'
                : 'Generating a response…'
              : idlePlaceholder
        }
        {...(suggestion &&
          suggestionPlaceholder(suggestion, fillFromSuggestion))}
        disabled={inputDisabled}
        autoFocus={autoFocus}
        slashCompact={harnessControls.compact}
        slashCommands={slashCommands}
        slashHarness={harness}
        onAddSecret={pastedKeys.addSecret}
        externalInput={externalInput}
        composerId={composerId}
        initialContent={resolvedInitialContent}
        functionEntries={functionEntries}
        searchFiles={searchFiles}
        mentionContext={mentionContext}
        onOpenFileMention={onOpenFileMention}
        menuFrameRef={card}
        onHistoryNav={onEditQueued ? handleHistoryNav : undefined}
      />
      <UseSuggestion
        suggestion={suggestion}
        shown={!dormant}
        accept={fillFromSuggestion}
      />
    </ComposerAttachmentsContext.Provider>
  )
  const compactRow = compact && mobileLayout
  const attachInputRef = useRef<HTMLInputElement>(null)

  // A new chat has where it works, and what it may do, in a row under the box;
  // its headline has the folder. Both are gone from there once the first
  // message is on its way, and while a notice asks for another folder.
  const below = showSuggestions && folderRow
  const folderInHeadline = below && !folderInRow
  // In both phone layouts: a message can be sent from either.
  const permissionButton =
    permissionNote || permissionModeDecides ? (
      <PermissionButton
        note={permissionNote}
        mode={permissionModeLoading ? null : permissionMode}
        loading={permissionModeLoading}
        named={below}
        // A note is explained in the sheet; a mode is picked on its page.
        onOpen={() =>
          openMobileSettings(permissionNote ? 'settings' : 'permissions')
        }
      />
    ) : null
  const permissionPicker = permissionNote ? (
    <PermissionNotePill note={permissionNote} />
  ) : permissionModeDecides ? (
    <PermissionModePicker
      value={permissionMode}
      says={agentOptions?.view.modeSays}
      lockedReason={permissionModeLocked}
      onChange={onPermissionModeChange}
      disabled={optionsDisabled}
      loading={permissionModeLoading}
    />
  ) : null

  /* The strip on top of the card, at every width: the folder, the branch and,
     at its right end, the harness. A phone gets the same layout as the
     desktop, so its toolbar row keeps room for the agent and the model. */
  const showTray = workingDirShown && folderRow
  // Gone from sight it stays mounted: a worker's control that is making a
  // worktree when the first message goes still moves the chat, or says why not.
  const hadTray = useRef(false)
  if (showTray) hadTray.current = true
  const folderPicker: FolderPickerProps = {
    value: workingDir ?? null,
    onChange: (dir) => onWorkingDirChange?.(dir),
    externalError: workingDirError,
    defaultDir: defaultWorkingDir,
    worktrees: worktreePicker,
    noProject: workingDirNoProject,
  }
  const trayRef = useRef<HTMLDivElement>(null)
  const handledFolderRequest = useRef(folderRequest)
  // The row's picker takes a request for the folder itself.
  useEffect(() => {
    if (!folderRequest || handledFolderRequest.current === folderRequest) return
    handledFolderRequest.current = folderRequest
    if (folderInHeadline && folderRequest.part === 'folder') openInHeadline?.()
    else if (showTray && folderRequest.part === 'branch') {
      // After the palette has given the focus back.
      requestAnimationFrame(() => focusProjectControl(trayRef.current))
    }
  }, [folderRequest, showTray, folderInHeadline, openInHeadline])

  return (
    <div
      ref={shell}
      // The chat the person typed in last is where outside text goes when
      // several are open.
      onFocusCapture={() => markComposerUsed(composerId)}
      data-composer-streaming={isStreaming ? 'true' : undefined}
      data-composer-compact={compactRow ? 'true' : undefined}
      // learn-iii-composer: tour anchor (workers/learn-iii). Do not remove.
      className="learn-iii-composer composer-shell relative flex flex-col"
      {...pastedKeys.capture}
      data-composer-welcome={showSuggestions || undefined}
      // Leaving gives a queued message that is being edited back to the host.
      {...(browseId === null ? null : UNMOUNT_WHEN_LEFT)}
    >
      <div
        ref={card}
        data-suggestion-room={suggestionRoom || undefined}
        className={cn(
          'composer-card relative',
          composerCardClass,
          dragging && 'ring-3 ring-ring/50',
        )}
      >
        <div>
          {dragging ? (
            <div className="flex items-center justify-center border-b border-border px-3 py-2 font-mono text-xs text-ink-faint">
              {dragging === 'chat'
                ? 'drop to mention this chat'
                : `drop to attach · up to ${formatMegabytes(MAX_ATTACHMENT_BYTES)} each`}
            </div>
          ) : attachNotice ? (
            <div
              role="alert"
              data-attach-notice=""
              className="flex items-start gap-2 border-b border-border py-1.5 pr-1.5 pl-3 font-inter text-sm text-ink"
            >
              <TriangleAlert
                aria-hidden
                className="mt-1 size-4 shrink-0 text-warn"
              />
              <p className="min-w-0 flex-1 py-0.5 text-pretty">
                {attachNotice}
              </p>
              <IconButton
                label="Dismiss notice"
                tooltip={false}
                size="sm"
                onClick={() => setAttachNotice(null)}
              >
                <X aria-hidden />
              </IconButton>
            </div>
          ) : null}

          {header}

          {pastedKeys.strip}

          {/* The attachments are chips in the draft itself (see
              `lexical/AttachmentNode`): there is no strip above it. */}

          {compactRow ? (
            <div className="flex items-end gap-1 p-1">
              <Button
                variant="quiet"
                size="icon-touch"
                onPointerDown={(event) => event.preventDefault()}
                onClick={() => openMobileSettings('settings')}
                aria-label="attach files, model and settings"
                className="relative"
              >
                <Plus className="size-5 shrink-0" aria-hidden />
              </Button>
              {below ? null : permissionButton}
              <div className="composer-editor-slot min-w-0 flex-1">
                {editor}
              </div>
              <div onPointerDown={(event) => event.preventDefault()}>
                {renderActionButton()}
              </div>
            </div>
          ) : (
            <>
              <div className="composer-editor-slot px-1 pt-1">{editor}</div>

              {/* Tapping a toolbar button must not take the caret: on a phone the
 blur folds the card to one line and drops the keyboard, so the
 tap would land on a surface that just moved. The pickers open on
 click, which a cancelled pointerdown leaves alone. */}
              {/* One row at every phone width, never wrapping. Leading: what
 the message goes out with — the + menu (attach, model,
 permissions, memory, folder), the agent and the model, which
 truncates first. Trailing: mic and send together, where the
 thumb lands. */}
              <div
                className="composer-mobile-toolbar flex min-w-0 flex-nowrap items-center gap-2 px-2 pb-2 sm:hidden"
                onPointerDown={(event) => {
                  // Not for what a popup of these buttons sends up here: its
                  // search could never be tapped.
                  if (event.currentTarget.contains(event.target as Node))
                    event.preventDefault()
                }}
              >
                {/* The desktop's outlined +, as big as send beside it. */}
                <Button
                  variant="secondary"
                  size="icon"
                  onClick={() => openMobileSettings('settings')}
                  aria-label="attach files, model and settings"
                  className="relative"
                >
                  <Plus className="size-4 shrink-0" aria-hidden />
                </Button>
                {below ? null : permissionButton}
                <ComposerActionsSlot layout="narrow">
                  {agentPicker}
                </ComposerActionsSlot>
                {renderModelPicker('narrow')}
                <span aria-hidden className="min-w-2 flex-1" />
                {composerActions ? (
                  <div className="flex shrink-0 items-center">
                    <ComposerActionsSlot layout="narrow">
                      {composerActions}
                    </ComposerActionsSlot>
                  </div>
                ) : null}
                {renderActionButton()}
              </div>
            </>
          )}
          {mobileLayout ? (
            <input
              ref={attachInputRef}
              type="file"
              multiple
              hidden
              onChange={async (event) => {
                const files = Array.from(event.target.files ?? [])
                event.target.value = ''
                if (files.length > 0) {
                  handleAttach(await attachmentsFromFiles(files))
                }
              }}
            />
          ) : null}

          {/* Desktop toolbar: on the left what the message goes out with —
 attach, then a worker's controls (the judge), the agent and memory,
 each folding to its icon as the row narrows (`.composer-fold`), and
 permissions, whose word stays; on the right what answers — the harness and its
 model — then a worker's actions (the mic) and send. */}
          <div className="composer-desktop-toolbar hidden min-w-0 items-center gap-1 px-2 pb-2 sm:flex">
            {/* No `min-w-0`: this group keeps the width of its controls, so
                a narrow row squeezes the model's name and never draws the
                right-hand group over them. */}
            <div className="flex flex-1 items-center gap-1">
              {harnessControls.attachments ? (
                <AttachmentButton
                  onAttach={handleAttach}
                  disabled={inputDisabled}
                />
              ) : null}
              {composerControls ? (
                <span
                  className="composer-fold flex min-w-0 shrink-0 items-center gap-1"
                  data-fold="controls"
                >
                  {composerControls}
                </span>
              ) : null}
              {agentPicker ? (
                <span
                  className="composer-fold flex shrink-0 items-center"
                  data-fold="agent"
                >
                  <ComposerActionsSlot layout="wide">
                    {agentPicker}
                  </ComposerActionsSlot>
                </span>
              ) : null}
              {showMemoryBank && onMemoryBankChange ? (
                <span
                  className="composer-fold flex shrink-0 items-center"
                  data-fold="memory"
                >
                  <BankPicker
                    value={memoryBank ?? null}
                    onChange={onMemoryBankChange}
                    disabled={optionsDisabled}
                  />
                </span>
              ) : null}
              {agentOptions ? (
                <span
                  className="composer-fold flex shrink-0 items-center"
                  data-fold="agent-options"
                >
                  {/* A change made mid-turn waits for the next message, so
                      unlike the turn options it stays open while one runs. */}
                  <AgentOptionsMenu
                    options={agentOptions}
                    running={!!isStreaming}
                    permissionMode={
                      showPermissionMode && !permissionModeLoading
                        ? permissionMode
                        : null
                    }
                    disabled={blocked}
                  />
                </span>
              ) : null}
              {/* It folds only here: the row under a new chat's box has room. */}
              {permissionPicker && !below ? (
                <span
                  className="composer-fold flex shrink-0 items-center"
                  data-fold={permissionNote ? 'permission-note' : 'permissions'}
                >
                  {permissionPicker}
                </span>
              ) : null}
            </div>
            <div className="flex min-w-0 items-center justify-end gap-1">
              {renderModelPicker('wide')}
              <ComposerActionsSlot layout="wide">
                {composerActions}
              </ComposerActionsSlot>
              {/* ONE action button. Mid-stream the slot shows Stop, but the moment
 the composer holds queueable content (text or attachments) it
 flips to send — the editor advertises "queue a message…", and the
 click must queue it, not kill the turn. */}
              {renderActionButton()}
            </div>
          </div>
        </div>
      </div>
      <ComposerPlace
        ref={trayRef}
        below={below}
        strip={showTray}
        folderInRow={folderInRow}
        picker={
          showTray || (hadTray.current && workingDirShown) ? (
            <DirectoryPicker
              {...folderPicker}
              color={projectColor}
              locked={workingDirLocked}
              // Out of sight it takes no request, now or once it is back.
              disabled={
                optionsDisabled ||
                workingDirPending ||
                !showTray ||
                folderInHeadline
              }
              hidden={!showTray || folderInHeadline}
              openRequest={
                folderRequest?.part === 'folder' ? folderRequest.seq : undefined
              }
              triggerAppearance="chip"
              popoverAlign="start"
              className="min-w-0 max-w-[55%] shrink-0 [&>button]:h-7 [&>button]:rounded-md [&>button]:px-2 [&>button]:text-sm [&>button]:text-ink-faint [&>button:hover]:bg-surface-hover [&>button:hover]:text-ink"
            />
          ) : null
        }
        controls={projectControls}
        worktree={worktreeChoice}
        locked={optionsDisabled || workingDirPending}
        error={workingDirError}
        permissions={mobileLayout ? permissionButton : permissionPicker}
      />
      {/* The prompts stay mounted while a draft exists, faded and inert:
          clearing the draft brings them back where they were. */}
      {showSuggestions && !inputDisabled && !isStreaming ? (
        renderSuggestions ? (
          renderSuggestions({ dormant, fill: fillFromSuggestion })
        ) : (
          <StarterPrompts dormant={dormant} onPick={fillFromSuggestion} />
        )
      ) : null}

      <ChatSettingsSheet
        open={mobileSettingsOpen}
        openAt={settingsPage}
        onOpenChange={setMobileSettingsOpen}
        model={model}
        modelOptions={modelOptions}
        harness={harness}
        harnessChoice={harnessChoice}
        modelLockedReason={modelLockedReason}
        modelPausedReason={modelPaused}
        modelSwitching={modelSwitching}
        modelProviders={modelProviders}
        showReasoningEffort={harnessControls.effort}
        catalogLoading={catalogLoading}
        permissionMode={permissionMode}
        permissionModeLocked={permissionModeLocked}
        permissionModeLoading={permissionModeLoading}
        showPermissionMode={permissionModeDecides}
        permissionNote={permissionNote}
        thinkingLevel={thinkingLevel}
        speed={speed}
        onSpeedChange={onSpeedChange}
        modelOptionChoices={modelOptionChoices}
        onModelOptionsChange={onModelOptionsChange}
        modelOptionsError={modelOptionsError}
        showWorkingDir={showWorkingDir}
        workingDir={workingDir}
        showMemoryBank={showMemoryBank}
        memoryBank={memoryBank}
        disabled={optionsDisabled}
        modelDisabled={
          pickDisabled ||
          modelLocked ||
          lockedModel !== undefined ||
          (!harnessControls.model && !harnessChoice)
        }
        onModelChange={onModelChange}
        onMemoryBankChange={onMemoryBankChange}
        onThinkingLevelChange={onThinkingLevelChange}
        onPermissionModeChange={onPermissionModeChange}
        attachDisabled={inputDisabled}
        controls={composerControls}
        agentOptions={agentOptions}
        running={!!isStreaming}
        agentOptionsDisabled={blocked}
        onAttachFiles={
          mobileLayout && harnessControls.attachments
            ? () => {
                // Inside the tap, so the browser lets the picker open.
                attachInputRef.current?.click()
                setMobileSettingsOpen(false)
              }
            : undefined
        }
        onStartInBackground={
          background && newChat && (hasText || attachments.length > 0)
            ? () => {
                setMobileSettingsOpen(false)
                background.submit('new')
              }
            : undefined
        }
      />
    </div>
  )
}
