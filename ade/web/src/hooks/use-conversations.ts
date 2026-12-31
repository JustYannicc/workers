/**
 * Server-backed conversation store over the session-manager worker.
 *
 * Sessions ARE the conversations: the sidebar lists `session::list`, the
 * transcript hydrates from `session::messages`, and live rendering
 * reconciles the six `session::on-*` event functions (per
 * `session-manager/architecture/integration.md`). localStorage persists only
 * UI affordances (active id, last model), never transcripts.
 *
 * Lifecycle:
 * - "new chat" is a LOCAL DRAFT (`draft: true`, id `console-<uuid>`); the
 *   session is materialised by `ensureSession` on the first send so empty
 *   chats never litter the store.
 * - rename / model / thinking / skills changes write the console's metadata
 *   convention `{ surface, model, thinking_level, skills, title_manual, … }`
 *   (`CONSOLE_METADATA_KEYS`). On an engine with `session::patch-meta`
 *   (chat-projects D9) only those keys, plus the ones a write names, are
 *   sent (`set` / `unset`), so a key another writer owns — the harness's
 *   `project_id` — is never written back from a stale copy. Without it the
 *   write falls back to `session::set-meta`, whose metadata replaces
 *   WHOLESALE, so the full object is sent.
 * - the chat-projects keys (`project_id`, `title_by`) are read onto the
 *   conversation by `conversationProjectFields`.
 * - delete delegates the entire subtree to the harness; local cleanup waits
 *   for completion. Authoritative `session::on-deleted` events still reconcile.
 * - transcript content reconciles `message-added` / `message-updated`
 *   snapshots by entry, keeping the highest revision per entry
 *   (at-least-once, unordered delivery).
 *
 * When `serverEnabled` is false (mock backends / Storybook) everything is
 * in-memory drafts with the same API surface.
 */

import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { normalizeComposerPlaceholder } from '@/components/chat/agent-defaults'
import type { ProviderOptionSelection } from '@/components/chat/model-picker/lib/types'
import { forgetDraftsOf } from '@/components/chat/questions/answer-drafts'
import {
  draftWithPulledBack,
  filesWithPulledBack,
} from '@/components/chat/stop-queued'
import {
  agentIdFromSystemPrompt,
  DEFAULT_SYSTEM_PROMPT_STATE,
  type SystemPromptAddon,
  type SystemPromptState,
} from '@/components/chat/system-prompt-selection'
import { createDraftSync, type DraftSync } from '@/hooks/lib/draft-sync'
import { getChatProjectsState } from '@/hooks/use-chat-projects'
import { hasDesktopPointer } from '@/hooks/use-media-query'
import { useUnsentChats } from '@/hooks/use-unsent-chats'
import {
  createDraftAttachmentStore,
  createReplacedCopies,
  type DraftAttachmentChange,
  draftAttachmentIds,
  draftAttachmentsFromMeta,
  fileInTheWay,
  hasUnstoredDraftAttachments,
  reconcileDraftAttachments,
  releaseRemovedDraftAttachments,
  releaseStoredAttachments,
  removedStoredAttachmentIds,
} from '@/lib/attachments/draft-attachments'
import { createDraftUploads } from '@/lib/attachments/draft-uploads'
import { uploadAttachments } from '@/lib/attachments/store'
import { setConversationAccount } from '@/lib/backend/claude-accounts'
import { upsertSavedFolder } from '@/lib/backend/folders'
import {
  assignProject,
  type ChatProject,
  NO_PROJECT,
  projectOf,
} from '@/lib/backend/projects'
import {
  dismissBackgroundNotice,
  noticeInterrupted,
} from '@/lib/background-notices'
import { chainByKey } from '@/lib/chain-by-key'
import { SIDE_CHAT_KEEP_KEY, SIDE_CHAT_KEY } from '@/lib/chat-aside'
import { getChatCapabilities } from '@/lib/chat-capabilities'
import { retireChatDraftSeed } from '@/lib/chat-draft-seeds'
import { dropSetup } from '@/lib/chat-folder-setup'
import { isChatStarting, stopChatStart } from '@/lib/chat-start'
import { chatWindowSession } from '@/lib/chat-window-identity'
import { ringForCompletionEvent } from '@/lib/completion-bell'
import { claimDraftSend, requestComposerFocus } from '@/lib/composer-insert'
import { connectStoredDrafts } from '@/lib/composer-place'
import { refillComposers } from '@/lib/composer-refill'
import {
  applyPatchToMetadata,
  buildDetailsPatch,
  type ConversationDetailsDraft,
} from '@/lib/conversation-details'
import type { KeptDraft } from '@/lib/draft-after-break'
import { draftReplaced } from '@/lib/draft-replaced'
import { errText, isFunctionNotFound } from '@/lib/errors'
import {
  FILE_MENTION_RE,
  formatLineRange,
  parseFileMentionInner,
} from '@/lib/file-mention-token'
import {
  conversationHarnessId,
  DEFAULT_HARNESS_ID,
  getHarnessCatalog,
  sessionEarlierHarnesses,
  sessionHarnessId,
  takesProfiles,
} from '@/lib/harnesses'
import {
  forgetOldFiles,
  heldFiles,
  heldMessages,
  holdOn,
  isMessageHeld,
  isReturned,
  keepReturned,
  releaseMessage,
  returnMessage,
} from '@/lib/held-message'
import { getIiiClient, type IIIConnectionState } from '@/lib/iii-client'
import { publishLiveDraft, replaceLiveDraft } from '@/lib/live-drafts'
import { chatLabel, chatMentionViews } from '@/lib/mentions/live-views'
import { findMentions } from '@/lib/mentions/token'
import {
  getMentionViewState,
  mentionDeleted,
  mentionRenamed,
  refreshMentionViews,
} from '@/lib/mentions/views'
import {
  chatFields,
  type NewChatStart,
  namesSpeed,
  parseModelSelection,
} from '@/lib/new-chats'
import { onlyMoved } from '@/lib/only-moved'
import { forgetChat } from '@/lib/outbox'
import { forgetPanelStates } from '@/lib/panel-state'
import { referencesAsNames } from '@/lib/pasted-keys/store'
import { settleStashedIn } from '@/lib/prompt-stash'
import { readAtIn } from '@/lib/read-marks'
import { forgetSavedChats } from '@/lib/saved-copy/current'
import { newSessionId } from '@/lib/session-id'
import {
  deleteAttachment,
  ensureSession as ensureSessionApi,
  fetchTranscript,
  fetchTranscriptRange,
  fetchTranscriptTail,
  getSession,
  isInvalidCursorError,
  isMissingFunctionError,
  listOlderSessions,
  listSessions,
  onListedPages,
  patchSessionMeta,
  sessionChanges,
  setSessionMeta,
  TRANSCRIPT_OLDER_PAGE_LIMIT,
  TRANSCRIPT_TAIL_PAGE_LIMIT,
} from '@/lib/sessions/api'
import { briefFunctions } from '@/lib/sessions/brief-rows'
import {
  type DeleteSessionTreeOptions,
  deleteSessionTree,
} from '@/lib/sessions/delete-tree'
import {
  applyEntryUpsert,
  applyMessagePatch,
  belongsToEntry,
  clearTransientFlags,
  entryIdOfMessage,
  inChainOrder,
  isCallSettled,
  prependTranscript,
  timeThought,
  transcriptToMessages,
  WENT_BACK_CUSTOM_TYPE,
} from '@/lib/sessions/entry-mapper'
import {
  subscribeSessionDirectory,
  subscribeSessionTranscript,
} from '@/lib/sessions/events'
import {
  appendWaitingCall,
  isOutdated,
  keepCalls,
} from '@/lib/sessions/held-calls'
import type {
  MessageAddedEvent,
  MessageUpdatedEvent,
  MetaUpdatedEvent,
  SessionMeta,
  StatusChangedEvent,
  TranscriptItem,
} from '@/lib/sessions/types'
import { withoutGoalCommand } from '@/lib/slash-commands'
import { statusFailureOf } from '@/lib/status-failure'
import { nextStatusSince, withoutStatusSince } from '@/lib/status-since'
import {
  loadActiveId,
  loadDraftPick,
  loadDraftText,
  loadLastModel,
  loadLastSpeed,
  loadLastThinkingLevel,
  loadNewChatNoProject,
  saveActiveId,
  saveDraftPick,
  saveDraftText,
  saveLastModel,
  saveLastSpeed,
  saveLastThinkingLevel,
} from '@/lib/storage'
import {
  isUnsent,
  loadLegacyUnsentText,
  loadUnsentChats,
  unsentConversation,
} from '@/lib/unsent-chats'
import {
  type DraftContent,
  isDraftIn,
  sentMessages,
  wasSent,
} from '@/lib/unsent-elsewhere'
import { workingDirScopeNotice } from '@/lib/working-dir'
import { releaseConsoleClaimIfAny } from '@/lib/worktree-claims'
import {
  type AgentProfileChangeOptions,
  type AgentProfileSnapshot,
  type Attachment,
  type Conversation,
  type ConversationMetadataEdits,
  DEFAULT_SPEED,
  DEFAULT_THINKING_LEVEL,
  isConversationKind,
  type Message,
  type MessagePatch,
  type ModelId,
  type SpeedLevel,
  type SubagentAppearance,
  type SubagentColor,
  type SubagentIcon,
  type ThinkingLevel,
  type ThoughtMessage,
} from '@/types/chat'
import {
  type ArchivedConversations,
  useArchivedConversations,
} from './use-archived-conversations'
import type { ChatGrouping } from './use-chat-grouping'
import type { ChatPinning } from './use-chat-pinning'
import {
  type ChatSettling,
  type ChatSnoozing,
  useChatPlacement,
  useChatPlaces,
} from './use-chat-placement'
import { type ChatReading, useChatReading } from './use-chat-reading'
import { useDraftAfterBreak } from './use-draft-after-break'
import { useDraftCatchUp } from './use-draft-catch-up'
import { type DraftGroups, useDraftGroups } from './use-draft-groups'
import {
  type OlderConversations,
  useOlderConversations,
} from './use-older-conversations'

function uid(): string {
  return Math.random().toString(36).slice(2) + Date.now().toString(36)
}

/** Parse an id list serialized locally with JSON.stringify. */
function sessionIdsFromSignature(signature: string): string[] {
  return JSON.parse(signature) as string[]
}
export interface PendingCompletionBell {
  event: StatusChangedEvent
  previousConversation?: Conversation
}

export function shouldQueueCompletionBell(
  event: StatusChangedEvent,
  conversation: Conversation | undefined,
): boolean {
  return (
    conversation?.hierarchyResolved !== true &&
    event.previous_status === 'working' &&
    (event.status === 'done' || event.status === 'error')
  )
}

export function pendingCompletionBellAfterStatus(
  pending: PendingCompletionBell | undefined,
  event: StatusChangedEvent,
  conversation: Conversation | undefined,
): PendingCompletionBell | undefined {
  if (pending && event.timestamp <= pending.event.timestamp) return pending
  if (!shouldQueueCompletionBell(event, conversation)) return undefined
  return { event, previousConversation: conversation }
}

export function conversationBeforeQueuedCompletion(
  resolvedConversation: Conversation,
  pending: PendingCompletionBell,
): Conversation {
  return {
    ...resolvedConversation,
    status: pending.event.previous_status,
    serverStatusUpdatedAt: pending.previousConversation?.serverStatusUpdatedAt,
  }
}

export function shouldReplayQueuedCompletion(
  pending: PendingCompletionBell,
  meta: SessionMeta,
): boolean {
  return (
    meta.status === pending.event.status &&
    meta.updated_at >= pending.event.timestamp
  )
}

/** Composer-draft save cadence (`session::set-draft` is event-silent, so the
 *  only costs are the RPC and one JSONL append per flush). */
const DRAFT_SAVE_DEBOUNCE_MS = 500
const FILE_REFUSED = 'the session does not take it any more'
/** How long after a metadata event its session's updated_at is read back;
 * a burst on one session (a move, then its echo) is read once. */
const UPDATED_AT_READ_DELAY_MS = 300
/** A browser that sent a draft has saved its emptied composer by then. */
const SENT_DRAFT_READ_DELAY_MS = DRAFT_SAVE_DEBOUNCE_MS + 1_000
/** Enough of a chat's end to hold the message its turn began with. */
const SENT_READ_LIMIT = 50

/** A message is in the chat a moment after its turn began. */
const SENT_LOOK_AGAIN_MS = 2_000

/** One queued `session::set-draft` write. `attachmentIds` is the parked list
 *  when the chips changed; absent on a text-only save, which leaves the
 *  server's list alone (see `setSessionDraft`). */
export interface PendingDraft {
  id: string
  text: string
  attachmentIds?: string[]
}

/** What the last successful save for a session carried; `attachmentIds` is
 *  unknown until a save has sent the list once. */
export interface SavedDraft {
  text: string
  attachmentIds?: string[]
}

/**
 * A save can be skipped when the server already holds what it would write:
 * the same text and — if the save carries a list — the same list. A first
 * list (even an empty one, the post-send clear) always goes: the server side
 * has never been told, so nothing local can vouch for it.
 */
export function draftSaveIsRedundant(
  saved: SavedDraft | undefined,
  pending: PendingDraft,
): boolean {
  if (!saved || saved.text !== pending.text) return false
  if (pending.attachmentIds === undefined) return true
  if (saved.attachmentIds === undefined) return false
  return sameIds(saved.attachmentIds, pending.attachmentIds)
}

const idsOf = (chips: readonly Attachment[]) => chips.map(({ id }) => id)
const sameIds = (a: readonly string[], b: readonly string[]) =>
  a.length === b.length && a.every((id, i) => id === b[i])

/** Mention tokens read as their item (`@KAN-12`, `@fix login`) when its
 * view is cached — it is, for one just picked from the menu — else as
 * `@<provider>`; a raw `@kanban(id="6ac4…")` makes a useless title. */
export function mentionTitleText(text: string): string {
  const found = findMentions(text)
  if (found.length === 0) return text
  let out = ''
  let last = 0
  for (const mention of found) {
    out += text.slice(last, mention.index)
    const state = getMentionViewState(mention.name, mention.id)
    out +=
      state.status === 'ready'
        ? `@${state.view.hint || state.view.label}`
        : `@${mention.name}`
    last = mention.index + mention.token.length
  }
  return out + text.slice(last)
}

/** A `#file(/abs/path/src/a.ts:12-40)` token reads as `@a.ts:12-40`: the
 *  name the pill shows, not a path that fills the whole title. */
export function fileMentionTitleText(text: string): string {
  return text.replace(FILE_MENTION_RE, (_token, inner: string) => {
    const ref = parseFileMentionInner(inner)
    const folder = ref.path.endsWith('/')
    const name = ref.path.split('/').filter(Boolean).pop() ?? ref.path
    const range = ref.range ? `:${formatLineRange(ref.range)}` : ''
    return `@${name}${folder ? '/' : ''}${range}`
  })
}

/** Long enough that the sidebar's hover marquee and a wide tab show the
 *  whole ask; the row and the tab still clip it to their own width. */
const TITLE_MAX_CHARS = 60

/** An unsent chat's title: the same words as the New chat button. */
const UNTITLED_CHAT = 'New chat'

/** The ask as typed — its casing too, so `KAN-12`, `API` and file names
 *  keep their meaning and a derived title reads like a renamed one. */
export function deriveTitle(text: string): string {
  const named = referencesAsNames(withoutGoalCommand(text))
  const clean = fileMentionTitleText(mentionTitleText(named))
    .replace(/\s+/g, ' ')
    .trim()
  if (!clean) return UNTITLED_CHAT
  return clean.length > TITLE_MAX_CHARS
    ? `${clean.slice(0, TITLE_MAX_CHARS).trimEnd()}…`
    : clean
}

/** What a new chat opens with. */
export interface NewDraft {
  text: string
  title?: string
  /** A page put it in a column of its own, with words of the page's: it is
      not the person's draft until they write in it. */
  placed?: boolean
  /** It is set to "No project". */
  noProject?: boolean
  /** A folder to work in while the chat stays out of every project. */
  outsideProjectsIn?: string
}

export function emptyConversation(
  defaultModel: ModelId | null,
  defaultThinkingLevel: ThinkingLevel,
  draft?: NewDraft,
  defaultSpeed: SpeedLevel = DEFAULT_SPEED,
): Conversation {
  const now = Date.now()
  return {
    id: newSessionId(),
    title:
      draft?.title?.trim() || (draft ? deriveTitle(draft.text) : UNTITLED_CHAT),
    ...(draft
      ? {
          draftText: draft.text,
          titleManual: Boolean(draft.title?.trim()),
          ...(draft.placed ? { placedDraft: true as const } : {}),
        }
      : {}),
    ...(draft?.noProject ? { noProject: true } : {}),
    kind: 'user',
    model: defaultModel,
    thinkingLevel: defaultThinkingLevel,
    speed: defaultSpeed,
    // Drafts start with no working dir; ChatView pre-fills the last-used
    // harness project (data/harness-projects.json), or the stack's default
    // folder (harness::filesystem::info) when none was ever picked — both
    // validated against the live shell and always visible in the picker chip,
    // so the folder a chat operates in is never hidden from the user.
    workingDir: null,
    ...(draft?.outsideProjectsIn
      ? { workingDir: draft.outsideProjectsIn, projectId: NO_PROJECT }
      : {}),
    messages: [],
    started: false,
    status: 'idle',
    draft: true,
    hydrated: true,
    hierarchyResolved: true,
    createdAt: now,
    updatedAt: now,
  }
}

/** Nothing was said in it yet. A notice, of a send that failed say, is nothing said. */
export const nothingSaid = (c: Pick<Conversation, 'messages'>): boolean =>
  c.messages.every((m) => m.role === 'system')

/** The person chose something of an unsent chat's model: it is theirs now. */
const picked = (c: Conversation): Conversation =>
  c.draft && c.seatedBy !== 'picked' ? { ...c, seatedBy: 'picked' } : c

/** The pick beside the text of the new chat, whose id is another each time. */
const NEW_CHAT = 'new'

/** What a person picked for an unsent chat comes back with its text. */
function withPick(c: Conversation, key: string): Conversation {
  const pick = loadDraftPick(key) as { speed?: unknown } | undefined
  const selection = parseModelSelection(pick)
  if (!selection) return c
  const { thinkingLevel, modelOptions } = chatFields(selection.options)
  return {
    ...c,
    harness: selection.harness,
    model: selection.model,
    thinkingLevel,
    speed: typeof pick?.speed === 'string' ? pick.speed : DEFAULT_SPEED,
    modelOptions: modelOptions.length > 0 ? [...modelOptions] : undefined,
    seatedBy: 'picked',
  }
}

/** Remembers it once there is text; with the text it is forgotten. */
function keepPick(
  c: Conversation,
  text: string | undefined,
  /** The text of the new chat is this one's. */
  isNewChat: boolean,
): void {
  const pick =
    text && c.seatedBy === 'picked' && c.model
      ? {
          harness: conversationHarnessId(c),
          model: c.model,
          speed: c.speed,
          options: [
            { id: 'effort', value: c.thinkingLevel ?? DEFAULT_THINKING_LEVEL },
            ...(c.modelOptions ?? []),
          ],
        }
      : null
  saveDraftPick(c.id, pick)
  if (isNewChat) saveDraftPick(NEW_CHAT, pick)
}

/**
 * They chose another model: the default's speed and options were for its own.
 * A speed named among the options came with it, also once they changed the rest.
 */
const pickedModel = (c: Conversation): Conversation =>
  c.draft && (c.seatedBy === 'default' || namesSpeed(c.modelOptions))
    ? {
        ...picked(c),
        speed: loadLastSpeed() ?? DEFAULT_SPEED,
        modelOptions: undefined,
      }
    : picked(c)

/** The chat "new chat" should land on: an unsent draft with nothing in it yet,
    preferring the one in front of you. A written one is a chat of its own and
    keeps its place in the list. */
export function blankDraft(
  conversations: Conversation[],
  activeId: string | null,
  isWritten: (c: Conversation) => boolean,
): Conversation | undefined {
  // A notice (a send that failed) does not make it sent. One that starts right
  // now is on its way out: what is typed next belongs to another chat. One
  // that could not start is in the list, with its message.
  const unsent = (c: Conversation) =>
    isUnsent(c) &&
    // A page's own column, or somebody's words: not a blank chat.
    !c.placedDraft &&
    !isWritten(c) &&
    !isChatStarting(c.id) &&
    !isMessageHeld(c.id)
  return (
    conversations.find((c) => c.id === activeId && unsent(c)) ??
    conversations.find(unsent)
  )
}

const SUBAGENT_ICON_VALUES = new Set<SubagentIcon>([
  'agent',
  'code',
  'search',
  'terminal',
  'database',
  'test',
  'review',
  'docs',
  'design',
])
const SUBAGENT_COLOR_VALUES = new Set<SubagentColor>([
  'neutral',
  'blue',
  'purple',
  'teal',
  'green',
  'amber',
  'rose',
])

/**
 * Who started a child session, from `metadata.spawned_by`. Sessions written
 * before 0.26 name an observer's reaction `trigger`.
 */
function spawnedByOf(value: unknown): Conversation['spawnedBy'] {
  if (value === 'agent') return 'agent'
  if (value === 'observer' || value === 'trigger') return 'observer'
  return undefined
}

function decodeSubagentAppearance(
  value: unknown,
): SubagentAppearance | undefined {
  if (typeof value !== 'object' || value === null) return undefined
  const raw = value as Record<string, unknown>
  const name = typeof raw.name === 'string' ? raw.name.trim() : ''
  if (!name) return undefined
  const icon =
    typeof raw.icon === 'string' &&
    SUBAGENT_ICON_VALUES.has(raw.icon as SubagentIcon)
      ? (raw.icon as SubagentIcon)
      : undefined
  const color =
    typeof raw.color === 'string' &&
    SUBAGENT_COLOR_VALUES.has(raw.color as SubagentColor)
      ? (raw.color as SubagentColor)
      : undefined
  return {
    name: Array.from(name).slice(0, 48).join(''),
    ...(icon ? { icon } : {}),
    ...(color ? { color } : {}),
  }
}

/**
 * Wire shape for `metadata.system_prompt`. Undefined for the `default`
 * choice, so the key is absent rather than present-and-empty (same
 * convention as `fs_scope` / `memory_bank`).
 */
function encodeSystemPrompt(
  s: SystemPromptState | undefined,
): Record<string, unknown> | undefined {
  if (!s) return undefined
  const addons = (s.addons ?? []).map(({ kind, name, body }) => ({
    kind,
    name,
    body,
  }))
  if (s.choice === 'default' && addons.length === 0) return undefined
  return {
    choice:
      s.choice === 'default'
        ? 'default'
        : s.choice === 'custom'
          ? 'custom'
          : { named: s.choice.named },
    strategy: s.strategy,
    named_body: s.namedBody,
    ...(addons.length > 0 ? { addons } : {}),
  }
}

/**
 * Decode `metadata.system_prompt` defensively — it is untrusted wire JSON,
 * and an unreadable value must degrade to the default rather than throw.
 *
 * ponytail: only the `{named}` and `default`-with-addons shapes round-trip.
 * `custom` cannot reach here today because the sole writer is the
 * new-session picker, which renders no `custom…` row; extend this if
 * another surface ever persists a free-text choice.
 */
function decodeSystemPrompt(v: unknown): SystemPromptState {
  if (typeof v !== 'object' || v === null) return DEFAULT_SYSTEM_PROMPT_STATE
  const md = v as Record<string, unknown>
  const choice = md.choice
  const named =
    typeof choice === 'object' &&
    choice !== null &&
    typeof (choice as Record<string, unknown>).named === 'string'
      ? ((choice as Record<string, unknown>).named as string)
      : null
  const addons: SystemPromptAddon[] = Array.isArray(md.addons)
    ? (md.addons as unknown[]).flatMap((a): SystemPromptAddon[] => {
        if (typeof a !== 'object' || a === null) return []
        const r = a as Record<string, unknown>
        return r.kind === 'skill' &&
          typeof r.name === 'string' &&
          typeof r.body === 'string'
          ? [{ kind: r.kind, name: r.name, body: r.body }]
          : []
      })
    : []
  if (!named && addons.length === 0) return DEFAULT_SYSTEM_PROMPT_STATE
  return {
    choice: named ? { named } : 'default',
    strategy: md.strategy === 'override' ? 'override' : 'enrich',
    namedBody: named && typeof md.named_body === 'string' ? md.named_body : '',
    customText: '',
    addons,
  }
}

function decodeSkills(v: unknown): string[] | undefined {
  if (!Array.isArray(v)) return undefined
  const skills = [
    ...new Set(v.filter((id): id is string => typeof id === 'string' && !!id)),
  ]
  return skills.length > 0 ? skills : undefined
}

function decodeAgentProfile(value: unknown): AgentProfileSnapshot | undefined {
  if (typeof value !== 'object' || value === null) return undefined
  const raw = value as Record<string, unknown>
  const id = typeof raw.id === 'string' ? raw.id.trim() : ''
  if (!id) return undefined
  const name = typeof raw.name === 'string' ? raw.name.trim() : ''
  const icon =
    typeof raw.icon === 'string' &&
    SUBAGENT_ICON_VALUES.has(raw.icon as SubagentIcon)
      ? (raw.icon as SubagentIcon)
      : undefined
  const color =
    typeof raw.color === 'string' &&
    SUBAGENT_COLOR_VALUES.has(raw.color as SubagentColor)
      ? (raw.color as SubagentColor)
      : undefined
  const model = typeof raw.model === 'string' ? raw.model.trim() : ''
  const reasoningEffort =
    typeof raw.reasoning_effort === 'string'
      ? raw.reasoning_effort.trim()
      : typeof raw.reasoningEffort === 'string'
        ? raw.reasoningEffort.trim()
        : ''
  const composerPlaceholder = normalizeComposerPlaceholder(
    raw.composer_placeholder,
  )
  return {
    id,
    name: name || id,
    ...(model ? { model } : {}),
    ...(reasoningEffort ? { reasoningEffort } : {}),
    ...(icon ? { icon } : {}),
    ...(color ? { color } : {}),
    ...(composerPlaceholder ? { composerPlaceholder } : {}),
  }
}

function decodeSessionSelections(
  md: Record<string, unknown>,
  started: boolean,
): Pick<
  Conversation,
  'systemPrompt' | 'agentProfile' | 'skills' | 'legacySkillMigration'
> {
  const systemPrompt = decodeSystemPrompt(md.system_prompt)
  const legacyAgentId = agentIdFromSystemPrompt(systemPrompt)
  const agentProfile =
    decodeAgentProfile(md.agent_profile) ??
    (legacyAgentId ? { id: legacyAgentId, name: legacyAgentId } : undefined)
  const skills = decodeSkills(md.skills)
  const hasLegacySkills = systemPrompt.addons.length > 0
  return {
    systemPrompt,
    agentProfile,
    skills,
    legacySkillMigration:
      !started && hasLegacySkills
        ? { state: 'candidate', metadata: md }
        : undefined,
  }
}

function finalizeLegacySkillMigration(c: Conversation): Conversation {
  const migration = c.legacySkillMigration
  if (migration?.state !== 'candidate') return c

  const legacySkills = decodeSystemPrompt(
    migration.metadata.system_prompt,
  ).addons.map((addon) => addon.name)
  const skills = Object.hasOwn(migration.edits ?? {}, 'skills')
    ? migration.edits?.skills
    : Array.isArray(migration.metadata.skills)
      ? decodeSkills(migration.metadata.skills)
      : legacySkills.length
        ? [...new Set(legacySkills)]
        : undefined
  const systemPrompt = c.systemPrompt
    ? {
        ...c.systemPrompt,
        addons: [],
      }
    : undefined
  const migrated = { ...c, systemPrompt, skills }
  const metadata = migrationMetadataFor(migrated, migration.metadata)

  return {
    ...migrated,
    sessionMetadata: metadata,
    legacySkillMigration: {
      state: 'ready',
      metadata,
      ...(migration.edits ? { edits: migration.edits } : {}),
    },
  }
}

function reconcileLegacySkillMigration(
  previous: Conversation | undefined,
  next: Conversation,
): Conversation {
  const migration = previous?.legacySkillMigration
  if (!migration) return next
  const edits = migration.edits
  const current = edits ? { ...next, ...edits } : next

  if (migration.state === 'candidate') {
    if (!edits) return next
    const incomingCandidate =
      next.legacySkillMigration?.state === 'candidate'
        ? next.legacySkillMigration
        : undefined
    const candidate = incomingCandidate
      ? {
          ...incomingCandidate,
          metadata: {
            ...migration.metadata,
            ...incomingCandidate.metadata,
          },
          edits,
        }
      : migration
    return {
      ...current,
      ...(!incomingCandidate && !Object.hasOwn(edits, 'systemPrompt')
        ? { systemPrompt: previous.systemPrompt }
        : {}),
      legacySkillMigration: candidate,
    }
  }

  if (next.legacySkillMigration?.state === 'candidate') {
    return finalizeLegacySkillMigration({
      ...current,
      legacySkillMigration: {
        ...next.legacySkillMigration,
        metadata: migration.metadata
          ? {
              ...migration.metadata,
              ...next.legacySkillMigration.metadata,
            }
          : next.legacySkillMigration.metadata,
        ...(edits ? { edits } : {}),
      },
    })
  }
  if (migration.state === 'ready' && edits) {
    return {
      ...current,
      legacySkillMigration: { ...migration, edits },
    }
  }
  return {
    ...current,
    legacySkillMigration: {
      state: 'empty',
      ...(migration.metadata ? { metadata: migration.metadata } : {}),
      ...(edits ? { edits } : {}),
    },
  }
}

/** chat-archive §1: a conversation is archived when its root session's
 * metadata has `archived_at` (epoch ms), which only `session::archive` and
 * `session::unarchive` write. */
export function isArchivedMetadata(
  metadata: Readonly<Record<string, unknown>> | null | undefined,
): boolean {
  return typeof metadata?.archived_at === 'number'
}

/** The parent a session's metadata names, the link the archive's tree walk
 * follows: `parent_session_id`, else `side_chat_of` (non-empty strings). */
export function parentSessionIdOf(
  metadata: Readonly<Record<string, unknown>> | null | undefined,
): string | undefined {
  for (const key of ['parent_session_id', 'side_chat_of']) {
    const value = metadata?.[key]
    if (typeof value === 'string' && value.length > 0) return value
  }
  return undefined
}

/** What this client knows of archived conversations (chat-archive §7).
 *
 * The records stay: an archived conversation's sessions keep their
 * `Conversation` (a pinned panel goes on showing it), and the sidebar list
 * leaves out every session whose tree this knowledge calls archived
 * (`visibleConversations`).
 *
 * - `roots`: the archived roots, `parents`: every parent link seen (a
 *   sub-agent of an archived conversation is never listed, so the list alone
 *   cannot say where it hangs).
 * - `lastEvent`: per root, the newest meta event applied and the archive
 *   state it carried (every meta event of a root carries its `archived_at`
 *   or its absence). Delivery is unordered: an older event is stale, and an
 *   event at the same time with the other state is a tie (the
 *   session-manager reads its clock under the session's write lock, so only
 *   two writes in one millisecond tie), settled by a read.
 * - `newsAt`: per root, the local `clock` at the last news about its archive
 *   state (an event newer than `lastEvent`, a tie, a read that applied). A
 *   read (a list page or an exact read) begun at `clock` c applies its view
 *   of a root only while that root's `newsAt` is still at most c, so news
 *   that arrived during the read wins, while a redelivered event (no news)
 *   does not hold a read back.
 * - `version`: bumped on every change to what `visibleConversations` hides.
 */
export interface ArchiveKnowledge {
  roots: Set<string>
  parents: Map<string, string>
  lastEvent: Map<string, { at: number; archived: boolean }>
  clock: number
  newsAt: Map<string, number>
  version: number
}

export function emptyArchiveKnowledge(): ArchiveKnowledge {
  return {
    roots: new Set(),
    parents: new Map(),
    lastEvent: new Map(),
    clock: 0,
    newsAt: new Map(),
    version: 0,
  }
}

/** A tie's read that fails is tried again this many times, after this long,
 * doubling each time (chat-archive §7). */
const TIE_READ_RETRIES = 3
const TIE_READ_RETRY_MS = 250

/** The clock a read takes when it begins (`applyArchiveRead`). */
export function archiveReadBegins(knowledge: ArchiveKnowledge): number {
  return knowledge.clock
}

function archiveNews(knowledge: ArchiveKnowledge, rootId: string): void {
  knowledge.clock += 1
  knowledge.newsAt.set(rootId, knowledge.clock)
}

function setArchived(
  knowledge: ArchiveKnowledge,
  rootId: string,
  archived: boolean,
): boolean {
  if (archived === knowledge.roots.has(rootId)) return false
  if (archived) knowledge.roots.add(rootId)
  else knowledge.roots.delete(rootId)
  knowledge.version += 1
  return true
}

/** Take a root's meta event: `stale` (older than the newest applied: its
 * archive state is ignored), `same` (no news about the archive state: a
 * redelivery, or the state this client holds), `changed` (newer, and the
 * root's archive state flipped), or `tie` (the same time as the newest
 * applied but the other state: the caller reads the root). */
export function applyArchiveEvent(
  knowledge: ArchiveKnowledge,
  rootId: string,
  archived: boolean,
  timestamp: number,
): 'stale' | 'same' | 'changed' | 'tie' {
  const last = knowledge.lastEvent.get(rootId)
  if (last !== undefined && timestamp < last.at) return 'stale'
  if (last !== undefined && timestamp === last.at) {
    if (archived === last.archived) return 'same'
    knowledge.lastEvent.set(rootId, { at: timestamp, archived })
    archiveNews(knowledge, rootId)
    return 'tie'
  }
  knowledge.lastEvent.set(rootId, { at: timestamp, archived })
  archiveNews(knowledge, rootId)
  return setArchived(knowledge, rootId, archived) ? 'changed' : 'same'
}

/** Apply what a read begun at `began` (`archiveReadBegins`) found of a root:
 * ignored when news about it arrived during the read; otherwise it is the
 * newest word (a read begun earlier and answering later is ignored in turn).
 * True when the root's archive state flipped. */
export function applyArchiveRead(
  knowledge: ArchiveKnowledge,
  rootId: string,
  archived: boolean,
  began: number,
): boolean {
  if ((knowledge.newsAt.get(rootId) ?? 0) > began) return false
  archiveNews(knowledge, rootId)
  return setArchived(knowledge, rootId, archived)
}

/** Forget everything about a deleted session. */
export function forgetArchiveSession(
  knowledge: ArchiveKnowledge,
  sessionId: string,
): void {
  if (knowledge.roots.delete(sessionId)) knowledge.version += 1
  if (knowledge.parents.delete(sessionId)) knowledge.version += 1
  knowledge.lastEvent.delete(sessionId)
  knowledge.newsAt.delete(sessionId)
}

/** Remember `sessionId`'s parent link from metadata read or received for
 * it: a link replaces the one seen, and metadata naming none (a side chat
 * kept as a conversation of its own) drops it. Without metadata nothing is
 * known. A read begun at `began` before news about the session (an event
 * newer than the read) changes nothing. */
export function rememberParentLink(
  knowledge: ArchiveKnowledge,
  sessionId: string,
  metadata: Readonly<Record<string, unknown>> | null | undefined,
  began?: number,
): void {
  if (metadata === undefined || metadata === null) return
  if (began !== undefined && (knowledge.newsAt.get(sessionId) ?? 0) > began)
    return
  const parent = parentSessionIdOf(metadata)
  if (knowledge.parents.get(sessionId) === parent) return
  if (parent === undefined) knowledge.parents.delete(sessionId)
  else knowledge.parents.set(sessionId, parent)
  knowledge.version += 1
}

/** Whether a session belongs to an archived conversation: it is an archived
 * root, its `root_session_id` is one, or its parent chain (`metadata` first,
 * then `links`, the links seen so far by default) reaches one. A cycle ends
 * the walk. */
export function inArchivedTree(
  knowledge: ArchiveKnowledge,
  sessionId: string,
  metadata?: Readonly<Record<string, unknown>> | null,
  links: ReadonlyMap<string, string> = knowledge.parents,
): boolean {
  if (knowledge.roots.size === 0) return false
  if (knowledge.roots.has(sessionId)) return true
  const root = metadata?.root_session_id
  if (typeof root === 'string' && knowledge.roots.has(root)) return true
  const seen = new Set([sessionId])
  // Metadata read for the session is its own word on its parent.
  let id =
    metadata === undefined || metadata === null
      ? links.get(sessionId)
      : parentSessionIdOf(metadata)
  while (id !== undefined && !seen.has(id)) {
    if (knowledge.roots.has(id)) return true
    seen.add(id)
    id = links.get(id)
  }
  return false
}

/** `inArchivedTree` of a record: its metadata's links, else its
 * `parentId` (a record made before its metadata was read), else the links
 * seen. A local draft never is. */
export function conversationInArchivedTree(
  knowledge: ArchiveKnowledge,
  conversation: Conversation,
  links: ReadonlyMap<string, string> = knowledge.parents,
): boolean {
  if (conversation.draft || knowledge.roots.size === 0) return false
  const metadata = conversation.sessionMetadata
  return inArchivedTree(
    knowledge,
    conversation.id,
    conversation.parentId && parentSessionIdOf(metadata) === undefined
      ? { ...metadata, parent_session_id: conversation.parentId }
      : metadata,
    links,
  )
}

/** The links seen, and each record's own (its metadata's, else its
 * `parentId`): every way up a held tree. */
function recordLinks(
  conversations: readonly Conversation[],
  knowledge: ArchiveKnowledge,
): Map<string, string> {
  const links = new Map(knowledge.parents)
  for (const conversation of conversations) {
    const parent =
      parentSessionIdOf(conversation.sessionMetadata) ?? conversation.parentId
    if (parent) links.set(conversation.id, parent)
    else if (conversation.sessionMetadata !== undefined)
      links.delete(conversation.id)
  }
  return links
}

/** Whether `sessionId` belongs to an archived conversation, following its
 * `metadata` (else its record's links), the links seen and every held
 * record's own link. */
export function heldSessionInArchivedTree(
  knowledge: ArchiveKnowledge,
  conversations: readonly Conversation[],
  sessionId: string,
  metadata?: Readonly<Record<string, unknown>> | null,
): boolean {
  if (knowledge.roots.size === 0) return false
  const links = recordLinks(conversations, knowledge)
  const held =
    metadata === undefined
      ? conversations.find((conversation) => conversation.id === sessionId)
      : undefined
  return held
    ? conversationInArchivedTree(knowledge, held, links)
    : inArchivedTree(knowledge, sessionId, metadata, links)
}

/** The conversations the sidebar lists: every record but the sessions of an
 * archived conversation (the root, its sub-agents and side chats, through
 * their own links, `root_session_id` or the links seen). Local drafts stay.
 * The same array when nothing is hidden. */
export function visibleConversations(
  conversations: Conversation[],
  knowledge: ArchiveKnowledge,
): Conversation[] {
  if (knowledge.roots.size === 0) return conversations
  const links = recordLinks(conversations, knowledge)
  const visible = conversations.filter(
    (conversation) =>
      !conversationInArchivedTree(knowledge, conversation, links),
  )
  return visible.length === conversations.length ? conversations : visible
}

/** Read up `meta`'s parent chain until a listed session (never archived: the
 * sidebar lists none), a known archived root, a root or a cycle, remembering
 * each link and each archived root on the way (a read begun at `began`; at
 * most 8 reads). `false` when one of them failed, so that it isn't known. */
export async function readArchivedAncestry(
  knowledge: ArchiveKnowledge,
  meta: SessionMeta,
  listed: ReadonlySet<string>,
  read: (sessionId: string) => Promise<SessionMeta | null>,
  began: number,
): Promise<boolean> {
  const seen = new Set([meta.session_id])
  let id = parentSessionIdOf(meta.metadata)
  for (let reads = 0; id !== undefined && reads < 8; reads++) {
    if (seen.has(id) || listed.has(id) || knowledge.roots.has(id)) return true
    seen.add(id)
    let parent: SessionMeta | null
    try {
      parent = await read(id)
    } catch {
      return false
    }
    if (!parent) return true
    rememberParentLink(knowledge, id, parent.metadata, began)
    if (isArchivedMetadata(parent.metadata)) {
      applyArchiveRead(knowledge, id, true, began)
      return true
    }
    id = parentSessionIdOf(parent.metadata)
  }
  return true
}

/** Whether a session read by itself is a row of the sidebar: not archived, not
 * a sub-agent (it shows under its conversation, once that is read) and not a
 * side chat, unless that was kept. */
export function hasRowOfItsOwn(meta: SessionMeta): boolean {
  const { metadata } = meta
  return (
    !isArchivedMetadata(metadata) &&
    !metadata?.parent_session_id &&
    (!metadata?.[SIDE_CHAT_KEY] || metadata[SIDE_CHAT_KEEP_KEY] === true)
  )
}

/** A fresh sidebar page (`archived: 'exclude'`, which never returns an
 * archived conversation) begun at `began`: a remembered archived root it
 * returns was unarchived while this client was not listening (a missed
 * event, a reconnect), unless news about it arrived during the request.
 * Returns the roots it brought back. */
export function reconcileListedArchives(
  knowledge: ArchiveKnowledge,
  listed: readonly SessionMeta[],
  began: number,
): string[] {
  const back: string[] = []
  for (const meta of listed) {
    const id = meta.session_id
    if (!knowledge.roots.has(id)) continue
    if (applyArchiveRead(knowledge, id, false, began)) back.push(id)
  }
  return back
}

/** What to read again after a fresh sidebar page, since a page leaves a row
 * out for an archive, a delete or paging alike: each listed-before row the
 * page omitted that the sidebar still shows (archived or deleted while this
 * client was not listening?), and each remembered archived root the page
 * did not return (unarchived meanwhile?). Drafts and `skip` (read anyway)
 * are left out. Sorted by id, for `nextRevalidationBatch`. */
export function revalidationCandidates(
  conversations: readonly Conversation[],
  knowledge: ArchiveKnowledge,
  listed: ReadonlySet<string>,
  skip: ReadonlySet<string>,
): string[] {
  const ids = new Set<string>()
  const links = recordLinks(conversations, knowledge)
  for (const conversation of conversations) {
    if (conversation.draft) continue
    if (listed.has(conversation.id) || skip.has(conversation.id)) continue
    if (conversationInArchivedTree(knowledge, conversation, links)) continue
    ids.add(conversation.id)
  }
  for (const root of knowledge.roots) {
    if (!listed.has(root) && !skip.has(root)) ids.add(root)
  }
  return [...ids].sort()
}

/**
 * Which of the sessions that changed while the client was away it takes in:
 * the ones it knows, the ones that belong on the pages of the list it has
 * read, and archived ones, which hide what it may hold of their tree. The
 * others come with their page. `read` names the parents of taken sub-agents
 * and side chats that neither side has: without them a child stands alone.
 */
export function changedRowsToTake(
  rows: readonly SessionMeta[],
  options: {
    known: ReadonlySet<string>
    listed: (meta: SessionMeta) => boolean
  },
): { take: SessionMeta[]; read: string[] } {
  const byId = new Map(rows.map((meta) => [meta.session_id, meta]))
  const take = new Map<string, SessionMeta>()
  const read = new Set<string>()
  const add = (meta: SessionMeta) => {
    if (take.has(meta.session_id)) return
    take.set(meta.session_id, meta)
    const parent = parentSessionIdOf(meta.metadata)
    if (parent === undefined || options.known.has(parent)) return
    const changed = byId.get(parent)
    if (changed) add(changed)
    else read.add(parent)
  }
  for (const meta of rows) {
    if (
      options.known.has(meta.session_id) ||
      options.listed(meta) ||
      isArchivedMetadata(meta.metadata)
    )
      add(meta)
  }
  return { take: [...take.values()], read: [...read] }
}

/** Whether `rows` name a chat from before `since` that is not `held`:
 * unarchived meanwhile, or changed again after a long time. Its sub-agents and
 * side chats did not change themselves, so only the list brings them. */
export function bringsBackATree(
  rows: readonly SessionMeta[],
  held: ReadonlySet<string>,
  since: number,
): boolean {
  return rows.some(
    (meta) =>
      !held.has(meta.session_id) &&
      parentSessionIdOf(meta.metadata) === undefined &&
      !isArchivedMetadata(meta.metadata) &&
      meta.created_at <= since,
  )
}

/** The next `limit` candidates after `after` (the last id read by the
 * previous pass), wrapping around: successive reconnects and refreshes go
 * through every candidate, `limit` reads at a time. */
export function nextRevalidationBatch(
  candidates: readonly string[],
  after: string | null,
  limit = 50,
): { ids: string[]; after: string | null } {
  if (candidates.length === 0) return { ids: [], after }
  const start = after === null ? 0 : candidates.findIndex((id) => id > after)
  const from = start < 0 ? 0 : start
  const ids: string[] = []
  for (let i = 0; i < Math.min(limit, candidates.length); i++) {
    ids.push(candidates[(from + i) % candidates.length])
  }
  return { ids, after: ids[ids.length - 1] }
}

/** Merge `patch` into session metadata; an `undefined` value removes the key. */
export function patchSessionMetadata(
  metadata: Readonly<Record<string, unknown>> | undefined,
  patch: Readonly<Record<string, unknown>>,
): Record<string, unknown> {
  const next: Record<string, unknown> = { ...(metadata ?? {}) }
  for (const [key, value] of Object.entries(patch)) {
    if (value === undefined) delete next[key]
    else next[key] = value
  }
  return next
}

/** A session's speed from its metadata (`speed`); absent = standard. */
export function speedFromMetadata(
  md: Readonly<Record<string, unknown>>,
): SpeedLevel {
  return typeof md.speed === 'string' && md.speed.trim().length > 0
    ? md.speed.trim()
    : DEFAULT_SPEED
}

/** The stored `fs_scope` of a chat's metadata. */
function storedScope(
  md: Readonly<Record<string, unknown>> | undefined,
): Record<string, unknown> | undefined {
  const scope = md?.fs_scope
  return typeof scope === 'object' && scope !== null
    ? (scope as Record<string, unknown>)
    : undefined
}

/** `fs_scope` for the folder a chat shows. What the server says of that same
 * folder (`own`, `shared_root`) stays; `moved_from` is about one move. */
function scopeFor(root: string, md: Conversation['sessionMetadata']) {
  const stored = storedScope(md)
  if (stored?.root !== root) return { root }
  const { moved_from: _movedFrom, ...kept } = stored
  return { ...kept, root }
}

/** What was chosen for the model beside effort and speed; absent = nothing. */
export function modelOptionsFromMetadata(
  md: Readonly<Record<string, unknown>>,
): ProviderOptionSelection[] | undefined {
  if (!Array.isArray(md.model_options)) return undefined
  return md.model_options.flatMap((row): ProviderOptionSelection[] => {
    const { id, value } = (row ?? {}) as Record<string, unknown>
    return typeof id === 'string' &&
      (typeof value === 'string' || typeof value === 'boolean')
      ? [{ id, value }]
      : []
  })
}

/** The console's session metadata convention (replaces wholesale on writes). */
export function metadataFor(
  c: Pick<
    Conversation,
    | 'model'
    | 'thinkingLevel'
    | 'speed'
    | 'modelOptions'
    | 'titleManual'
    | 'workingDir'
    | 'keepFolder'
    | 'memoryBank'
    | 'systemPrompt'
    | 'agentProfile'
    | 'skills'
    | 'sessionMetadata'
  >,
): Record<string, unknown> {
  const systemPrompt = encodeSystemPrompt(c.systemPrompt)
  const agentProfile = c.agentProfile
    ? {
        id: c.agentProfile.id,
        name: c.agentProfile.name,
        ...(c.agentProfile.model ? { model: c.agentProfile.model } : {}),
        ...(c.agentProfile.reasoningEffort
          ? { reasoning_effort: c.agentProfile.reasoningEffort }
          : {}),
        ...(c.agentProfile.icon ? { icon: c.agentProfile.icon } : {}),
        ...(c.agentProfile.color ? { color: c.agentProfile.color } : {}),
        ...(c.agentProfile.composerPlaceholder
          ? { composer_placeholder: c.agentProfile.composerPlaceholder }
          : {}),
      }
    : undefined
  // session::set-meta replaces metadata wholesale. Keep keys owned by the
  // harness (parent linkage and sub-agent presentation) and other surfaces,
  // while rebuilding the console-owned keys below so clearing one really
  // removes it.
  const {
    surface: _surface,
    model: _model,
    thinking_level: _thinkingLevel,
    speed: _speed,
    model_options: _modelOptions,
    // `mode` (ask | agent) is gone; drop it from sessions written before.
    mode: _legacyMode,
    title_manual: _titleManual,
    fs_scope: _fsScope,
    keep_folder: _keepFolder,
    memory_bank: _memoryBank,
    system_prompt: _systemPrompt,
    agent_profile: _agentProfile,
    skills: _skills,
    ...preserved
  } = c.sessionMetadata ?? {}
  return {
    ...preserved,
    surface: 'console',
    ...(c.model ? { model: c.model } : {}),
    ...(c.thinkingLevel && c.thinkingLevel !== DEFAULT_THINKING_LEVEL
      ? { thinking_level: c.thinkingLevel }
      : {}),
    ...(c.speed && c.speed !== DEFAULT_SPEED ? { speed: c.speed } : {}),
    ...(c.modelOptions ? { model_options: c.modelOptions } : {}),
    ...(c.titleManual ? { title_manual: true } : {}),
    ...(c.workingDir
      ? { fs_scope: scopeFor(c.workingDir, c.sessionMetadata) }
      : {}),
    ...(c.workingDir && c.keepFolder ? { keep_folder: true } : {}),
    ...(c.memoryBank ? { memory_bank: c.memoryBank } : {}),
    ...(systemPrompt ? { system_prompt: systemPrompt } : {}),
    ...(agentProfile ? { agent_profile: agentProfile } : {}),
    ...(c.skills?.length ? { skills: c.skills } : {}),
  }
}

export const CONSOLE_METADATA_KEYS = [
  'surface',
  'model',
  'thinking_level',
  'speed',
  'model_options',
  'title_manual',
  'fs_scope',
  'keep_folder',
  'memory_bank',
  'system_prompt',
  'agent_profile',
  'skills',
] as const

/**
 * The `session::patch-meta` body for one console write: the console-owned
 * keys (and the `extraKeys` a write named) as `set` when the full write
 * holds them and `unset` when it does not. The legacy `mode` key is always
 * dropped. Keys outside that list are left to whoever owns them.
 *
 * `fs_scope` is unset only by a write that names it: with its first message a
 * chat may get a folder from the harness, and the chat's heading is often
 * written before this console has heard of it.
 */
export function consoleMetadataPatch(
  full: Readonly<Record<string, unknown>>,
  extraKeys: Iterable<string> = [],
): { set: Record<string, unknown>; unset: string[] } {
  const named = new Set(extraKeys)
  const keys = new Set<string>([...CONSOLE_METADATA_KEYS, ...named])
  const set: Record<string, unknown> = {}
  const unset: string[] = ['mode']
  keys.delete('mode')
  for (const key of keys) {
    if (Object.hasOwn(full, key) && full[key] !== undefined)
      set[key] = full[key]
    else if (key !== 'fs_scope' || named.has(key)) unset.push(key)
  }
  return { set, unset }
}

/** What a new session starts with instead of its draft's: a worktree. */
export type SessionStart = Pick<
  Conversation,
  'workingDir' | 'projectId' | 'keepFolder'
>

/**
 * The `project_id` a new session is created with (chat-projects D8): the
 * one it was given (a project's "+"), else the project holding its folder.
 * A chat with no folder ("No project") gets `none`: the harness scopes it
 * to the stack's launch folder, and without the mark a project holding that
 * folder would take it on its first send or on "Bring".
 */
export function newSessionProjectId(
  conv: Pick<Conversation, 'projectId' | 'workingDir'>,
  projects: readonly Pick<ChatProject, 'id' | 'folders'>[],
): string | undefined {
  if (conv.projectId) return conv.projectId
  if (!conv.workingDir) return NO_PROJECT
  return projectOf(conv.workingDir, projects)?.id
}

/** The chat-projects keys (spec §0.4) read onto a conversation. */
export function conversationProjectFields(
  md: Readonly<Record<string, unknown>>,
): Pick<Conversation, 'projectId' | 'titleBy'> {
  return {
    projectId:
      typeof md.project_id === 'string' && md.project_id.length > 0
        ? md.project_id
        : undefined,
    titleBy: md.title_by === 'agent' ? 'agent' : undefined,
  }
}

function migrationMetadataFor(
  c: Conversation,
  base: Record<string, unknown>,
): Record<string, unknown> {
  const metadata = { ...base }
  for (const key of CONSOLE_METADATA_KEYS) delete metadata[key]
  return { ...metadata, ...metadataFor(c) }
}

export function applyConversationMetadataPatch(
  c: Conversation,
  patch: ConversationMetadataEdits,
  now = Date.now(),
): Conversation {
  if (c.sessionMetadata?.read_only === true && !Object.hasOwn(patch, 'title'))
    return c
  const normalized: ConversationMetadataEdits = Object.hasOwn(patch, 'skills')
    ? { ...patch, skills: patch.skills?.length ? patch.skills : undefined }
    : patch
  const migration = c.legacySkillMigration
  return {
    ...c,
    ...normalized,
    legacySkillMigration: migration
      ? {
          ...migration,
          edits: { ...migration.edits, ...normalized },
        }
      : undefined,
    updatedAt: now,
  }
}

export function metadataForWrite(c: Conversation): Record<string, unknown> {
  const migration = c.legacySkillMigration
  return migration?.metadata
    ? migrationMetadataFor(c, migration.metadata)
    : metadataFor(c)
}

/** The body of a write that replaces everything stored (a session-manager
 * without `session::patch-meta`). A stored folder this chat doesn't show goes
 * along, unless the write is about the folder. This console may not have heard
 * of it yet, so the server is asked first; `latest` is read after that. */
async function metadataForReplace(
  id: string,
  latest: () => Conversation | undefined,
  keys?: ReadonlySet<string>,
): Promise<Record<string, unknown>> {
  const asks = !keys?.has('fs_scope') && !latest()?.workingDir
  const stored = asks ? await getSession(id).catch(() => null) : null
  const c = latest()
  if (!c) return {}
  const full = metadataForWrite(c)
  const scope =
    storedScope(stored?.metadata ?? undefined) ?? storedScope(c.sessionMetadata)
  return scope && !keys?.has('fs_scope') ? { fs_scope: scope, ...full } : full
}

export function preSendMetaUpdate(c: Conversation): {
  session_id: string
  metadata: Record<string, unknown>
} | null {
  const migration = c.legacySkillMigration
  return !c.draft && c.started !== true && migration?.state === 'ready'
    ? {
        session_id: c.id,
        metadata: migrationMetadataFor(c, migration.metadata),
      }
    : null
}

export function completePreSendMetaUpdate(
  c: Conversation,
  pendingEdits: ConversationMetadataEdits | undefined,
): Conversation {
  const migration = c.legacySkillMigration
  if (migration?.state !== 'ready' || migration.edits !== pendingEdits) return c
  return {
    ...c,
    legacySkillMigration: {
      state: 'empty',
      metadata: migration.metadata,
      ...(migration.edits ? { edits: migration.edits } : {}),
    },
  }
}

export function conversationFromMeta(
  meta: SessionMeta,
  started = meta.message_count > 0,
  migrationPending = false,
): Conversation {
  const md = meta.metadata ?? {}
  const { systemPrompt, agentProfile, skills, legacySkillMigration } =
    decodeSessionSelections(md, started && !migrationPending)
  return {
    id: meta.session_id,
    title: meta.title || meta.session_id,
    serverTitled: Boolean(meta.title),
    titleManual: md.title_manual === true,
    ...conversationProjectFields(md),
    kind: isConversationKind(meta.kind) ? meta.kind : 'user',
    model:
      typeof md.model === 'string' && md.model.length > 0
        ? md.model
        : (agentProfile?.model ?? null),
    thinkingLevel:
      typeof md.thinking_level === 'string' && md.thinking_level.length > 0
        ? md.thinking_level
        : (agentProfile?.reasoningEffort ?? DEFAULT_THINKING_LEVEL),
    speed: speedFromMetadata(md),
    modelOptions: modelOptionsFromMetadata(md),
    workingDir:
      typeof md.fs_scope === 'object' &&
      md.fs_scope !== null &&
      typeof (md.fs_scope as Record<string, unknown>).root === 'string' &&
      ((md.fs_scope as Record<string, unknown>).root as string).length > 0
        ? ((md.fs_scope as Record<string, unknown>).root as string)
        : null,
    keepFolder: md.keep_folder === true || undefined,
    memoryBank:
      typeof md.memory_bank === 'string' && md.memory_bank.length > 0
        ? md.memory_bank
        : null,
    systemPrompt,
    agentProfile,
    harness: sessionHarnessId(meta),
    ...(!meta.harness?.trim() && sessionHarnessId(meta)
      ? { legacyHarness: true as const }
      : {}),
    earlierHarnesses: sessionEarlierHarnesses(meta.earlier_harnesses),
    skills,
    legacySkillMigration,
    started,
    sessionMetadata: md,
    serverMetaUpdatedAt: meta.updated_at,
    serverMetadataUpdatedAt: meta.updated_at,
    serverStatusUpdatedAt: meta.updated_at,
    subagentAppearance: decodeSubagentAppearance(md.subagent_display),
    hierarchyResolved: true,
    forkedFrom: meta.forked_from,
    forkPoint: meta.fork_point,
    parentId:
      typeof md.parent_session_id === 'string'
        ? md.parent_session_id
        : undefined,
    parentFunctionCallId:
      typeof md.function_call_id === 'string' ? md.function_call_id : undefined,
    depth: typeof md.depth === 'number' ? md.depth : undefined,
    spawnedBy: spawnedByOf(md.spawned_by),
    draftText:
      typeof meta.draft === 'string' && meta.draft.length > 0
        ? meta.draft
        : undefined,
    draftAttachments: draftAttachmentsFromMeta(meta),
    messages: [],
    status: meta.status,
    statusReason: meta.status_reason,
    statusFailure: statusFailureOf(meta.status_failure),
    statusChangedAt: meta.status_since,
    hydrated: false,
    createdAt: meta.created_at,
    updatedAt: meta.updated_at,
  }
}

/** The folder the harness moved this session to (`fs_scope.moved_from` is set
 * only by that move), when the move starts from the folder this chat shows.
 * The console's own metadata echoes carry no `moved_from`, so they never
 * re-root a chat. */
function movedWorkingDir(
  workingDir: string | null | undefined,
  md: Record<string, unknown>,
): string | null {
  const scope = md.fs_scope
  if (typeof scope !== 'object' || scope === null) return null
  const { root, moved_from: movedFrom } = scope as Record<string, unknown>
  if (typeof movedFrom !== 'string' || typeof root !== 'string' || !root)
    return null
  return workingDir == null || workingDir === movedFrom ? root : null
}

/** The folder the harness made for this chat with its first message
 * (`fs_scope.own`), while the chat shows none: a chat without a project. */
function ownWorkingDir(
  workingDir: string | null | undefined,
  md: Record<string, unknown>,
): string | null {
  return workingDir == null ? ownFolder(md) : null
}

/** The folder a chat's metadata says the harness made for it alone. */
function ownFolder(
  md: Readonly<Record<string, unknown>> | undefined,
): string | null {
  const { root, own } = storedScope(md) ?? {}
  return own === true && typeof root === 'string' && root ? root : null
}

/** Apply one partial metadata event without letting unordered delivery roll
 * back a newer title or sub-agent presentation event. A harness move of the
 * working directory re-roots the chat and, when it is open, leaves a
 * 'moved' row in its transcript. */
export function applyConversationMetadataEvent(
  conversation: Conversation,
  event: MetaUpdatedEvent,
): Conversation {
  if (
    conversation.serverMetadataUpdatedAt !== undefined &&
    event.timestamp < conversation.serverMetadataUpdatedAt
  ) {
    // A late earlier move is followed only when the newer move this chat
    // already holds continues from it, so it lands on the newest root.
    // shortcut: bridges one missing move and adds no 'moved' row, so three
    // or more moves delivered fully reversed leave the chat behind until a
    // re-list; upgrade if chained moves become common.
    const via = movedWorkingDir(conversation.workingDir, event.metadata ?? {})
    const newest =
      via && movedWorkingDir(via, conversation.sessionMetadata ?? {})
    return newest ? { ...conversation, workingDir: newest } : conversation
  }
  const md = event.metadata ?? {}
  const moved =
    event.harness !== undefined &&
    event.harness !== conversationHarnessId(conversation)
  const { systemPrompt, agentProfile, skills, legacySkillMigration } =
    decodeSessionSelections(
      md,
      conversation.started === true && !conversation.legacySkillMigration,
    )
  const movedTo = movedWorkingDir(conversation.workingDir, md)
  // Without a title it goes by its id, as when it is read (`conversationFromMeta`).
  const titleCleared = !event.title && conversation.serverTitled === true
  const workingDir = movedTo ?? ownWorkingDir(conversation.workingDir, md)
  const next: Conversation = {
    ...conversation,
    ...(workingDir ? { workingDir } : {}),
    title:
      event.title || (titleCleared ? event.session_id : conversation.title),
    serverTitled: Boolean(event.title),
    titleManual:
      md.title_manual === true || (!titleCleared && conversation.titleManual),
    ...conversationProjectFields(md),
    harness: moved ? event.harness : conversation.harness,
    earlierHarnesses:
      sessionEarlierHarnesses(event.earlier_harnesses) ??
      conversation.earlierHarnesses,
    model:
      typeof md.model === 'string' && md.model.length > 0
        ? md.model
        : (agentProfile?.model ?? (moved ? null : conversation.model)),
    thinkingLevel:
      typeof md.thinking_level === 'string' && md.thinking_level.length > 0
        ? md.thinking_level
        : (agentProfile?.reasoningEffort ?? DEFAULT_THINKING_LEVEL),
    speed: speedFromMetadata(md),
    modelOptions: modelOptionsFromMetadata(md),
    memoryBank:
      typeof md.memory_bank === 'string' && md.memory_bank.length > 0
        ? md.memory_bank
        : null,
    systemPrompt,
    agentProfile,
    skills,
    legacySkillMigration,
    sessionMetadata: md,
    subagentAppearance: decodeSubagentAppearance(md.subagent_display),
    serverMetaUpdatedAt: Math.max(
      conversation.serverMetaUpdatedAt ?? -Infinity,
      event.timestamp,
    ),
    serverMetadataUpdatedAt: event.timestamp,
    parentId:
      typeof md.parent_session_id === 'string'
        ? md.parent_session_id
        : conversation.parentId,
    parentFunctionCallId:
      typeof md.function_call_id === 'string'
        ? md.function_call_id
        : conversation.parentFunctionCallId,
    depth: typeof md.depth === 'number' ? md.depth : conversation.depth,
    spawnedBy: spawnedByOf(md.spawned_by) ?? conversation.spawnedBy,
    // `updatedAt` stays: the event's timestamp is when the metadata changed,
    // not the session's updated_at, which patch-meta with touch: false keeps
    // (bringing, moving and releasing conversations, chat-projects D50). The
    // hook reads updated_at back after the event (withServerUpdatedAt).
  }
  const reconciled = reconcileLegacySkillMigration(conversation, next)
  if (
    !movedTo ||
    reconciled.workingDir !== movedTo ||
    movedTo === conversation.workingDir ||
    !conversation.hydrated ||
    !conversation.started
  )
    return reconciled
  const notice = workingDirScopeNotice({
    path: movedTo,
    previousPath: conversation.workingDir ?? null,
    cause: 'moved',
  })
  return appendMessageToConversation(
    reconciled,
    {
      id: uid(),
      role: 'system',
      content: notice.content,
      tone: 'info',
      kind: 'working-dir',
      scope: notice.scope,
      createdAt: Date.now(),
    },
    reconciled.updatedAt,
  )
}

/** What the session holds unsent now: another browser changed or sent it. */
export function withServerDraft(
  conversation: Conversation,
  meta: Pick<SessionMeta, 'draft' | 'draft_attachments'>,
): Conversation {
  if (conversation.draft) return conversation
  return {
    ...conversation,
    draftText: meta.draft || undefined,
    draftAttachments: reconcileDraftAttachments(
      conversation.draftAttachments,
      draftAttachmentsFromMeta(meta),
    ),
  }
}

/** The session's own updated_at, read back after a metadata event: it only
 * ever moves a conversation's time forward, and a write that kept it
 * (touch: false) leaves the row's age and place alone. */
export function withServerUpdatedAt(
  conversation: Conversation,
  meta: Pick<SessionMeta, 'updated_at'>,
): Conversation {
  return meta.updated_at > conversation.updatedAt
    ? { ...conversation, updatedAt: meta.updated_at }
    : conversation
}

/** Apply one partial lifecycle event without letting an older delivery turn a
 * terminal sub-agent back into an active chip. */
export function applyConversationStatusEvent(
  conversation: Conversation,
  event: StatusChangedEvent,
): Conversation {
  if (
    conversation.serverStatusUpdatedAt !== undefined &&
    event.timestamp < conversation.serverStatusUpdatedAt
  ) {
    return conversation
  }
  return {
    ...conversation,
    status: event.status,
    awaitedTurn: undefined,
    statusReason: event.status_reason,
    statusFailure: statusFailureOf(event.status_failure),
    statusChangedAt:
      event.status_since ??
      (event.previous_status === event.status
        ? conversation.statusChangedAt
        : event.timestamp),
    statusSince: nextStatusSince(conversation.statusSince, event, Date.now()),
    serverMetaUpdatedAt: Math.max(
      conversation.serverMetaUpdatedAt ?? -Infinity,
      event.timestamp,
    ),
    serverStatusUpdatedAt: event.timestamp,
    // Turn over: drop dangling streaming/running flags.
    messages:
      event.status === 'working'
        ? conversation.messages
        : clearTransientFlags(conversation.messages),
    updatedAt: Math.max(conversation.updatedAt, event.timestamp),
  }
}

const EMPTY_MODEL_SET: ReadonlySet<string> = new Set()

export function applyCatalogModelFallback(
  conversations: Conversation[],
  validModels: ReadonlySet<string>,
  fallbackModel: ModelId,
  /** The catalog pick drafts received before a provider default was known;
      untouched drafts still on it move to `fallbackModel`. */
  interimModel: ModelId | null = null,
  /** The model a new chat starts on now (`startingModel`); untouched drafts
      follow it, so one seated on a fallback while the person's last model
      was still loading moves back once that model is offered again. */
  draftModel: ModelId | null = null,
  /** The person's picked model when this page saw it offered and the
      catalog lacks it now: its provider is restarting or reconnecting, not
      gone. A draft on it keeps it (the picker marks it unavailable) instead
      of hopping to another provider and back. */
  missingNow: ReadonlySet<string> = EMPTY_MODEL_SET,
  /** Unsent chats somebody wrote in keep the model they were set up with,
      like a sent one: only a blank one, or one this page itself seated on a
      model, follows the last pick. */
  keepsModel: (c: Conversation) => boolean = () => false,
  /** The effort that goes with `draftModel`; null leaves a draft its own. */
  draftLevel: ThinkingLevel | null = null,
): Conversation[] {
  let changed = false
  const next = conversations.map((c) => {
    // Its message waits for this model, and no other.
    if (isMessageHeld(c.id) || isChatStarting(c.id)) return c
    // The list is iii's, and another harness's models are never in it.
    // Foreign drafts get their model from ChatView's starting-model effect,
    // and one on the default for new chats from the harness.
    if (c.seatedBy === 'default') return c
    // Picked by hand: it does not follow the model used last.
    if (c.seatedBy === 'picked' && c.model && validModels.has(c.model)) return c
    if (c.harness && c.harness !== DEFAULT_HARNESS_ID) return c
    if (c.model && missingNow.has(c.model)) return c
    if (c.draft && c.model && keepsModel(c)) return c
    if (
      draftModel &&
      validModels.has(draftModel) &&
      c.draft &&
      nothingSaid(c) &&
      !c.agentProfile?.model
    ) {
      if (c.model === draftModel) return c
      changed = true
      return {
        ...c,
        model: draftModel,
        ...(draftLevel === null || c.agentProfile?.reasoningEffort
          ? {}
          : { thinkingLevel: draftLevel }),
      }
    }
    if (c.model && validModels.has(c.model)) {
      if (
        interimModel &&
        interimModel !== fallbackModel &&
        c.draft &&
        c.model === interimModel &&
        nothingSaid(c)
      ) {
        changed = true
        return { ...c, model: fallbackModel }
      }
      return c
    }
    // A profile model is authoritative even when the live catalog no longer
    // advertises it. Directory deliberately keeps retired ids loadable so
    // the send path can surface the real resolution error; silently swapping
    // in the first catalog model would run the profile on the wrong model.
    if (c.agentProfile?.model) return c
    // A sent chat keeps its model even while the catalog lacks it: a
    // provider that is restarting (or whose key is being re-entered) drops
    // out of the list for a moment, and moving the chat to the fallback then
    // switched its next turn to another provider and account without a word.
    // A model that is really gone fails on send, where the person picks one.
    // A discovered session with no model stays null too: the chat view reads
    // it from the transcript. Only console drafts get the catalog default.
    if (!c.draft) return c
    changed = true
    return { ...c, model: fallbackModel }
  })
  return changed ? next : conversations
}

/** Keep a just-selected session even if `session::on-created` has not yet
 *  inserted it into the sidebar list. Without this, the boot-time "always
 *  have an active chat" effect snaps back to conversations[0]. */
export function resolveActiveConversationId(input: {
  conversationIds: readonly string[]
  activeId: string | null
  pendingSelectId: string | null
}): { activeId: string | null; pendingSelectId: string | null } {
  const { conversationIds, activeId, pendingSelectId } = input
  if (conversationIds.length === 0) {
    return { activeId, pendingSelectId }
  }
  if (pendingSelectId) {
    if (conversationIds.includes(pendingSelectId)) {
      return { activeId: pendingSelectId, pendingSelectId: null }
    }
    return { activeId: pendingSelectId, pendingSelectId }
  }
  if (!activeId || !conversationIds.includes(activeId)) {
    return { activeId: conversationIds[0], pendingSelectId: null }
  }
  return { activeId, pendingSelectId: null }
}

/**
 * Mark every backgrounded server-backed conversation stale so the next
 * activation re-hydrates it. A transcript subscription exists only for the
 * ACTIVE session, so entry events emitted while a session is backgrounded
 * are lost — a function call caught mid-snapshot freezes as `ƒ …` with an
 * empty request/response until durable truth is re-fetched. Returns the
 * same array when nothing changed.
 */
export function markBackgroundedStale(
  conversations: Conversation[],
  activeId: string | null,
): Conversation[] {
  let changed = false
  const next = conversations.map((c) => {
    if (c.id === activeId || c.draft || !c.hydrated) return c
    changed = true
    return { ...c, hydrated: false }
  })
  return changed ? next : conversations
}

/** Mark server sessions that have no mounted chat panel stale. Unlike the
 * legacy active-only helper, this keeps every visible side-by-side panel
 * hydrated and live. */
export function markUnwatchedStale(
  conversations: Conversation[],
  watchedIds: ReadonlySet<string>,
): Conversation[] {
  let changed = false
  const next = conversations.map((c) => {
    if (watchedIds.has(c.id) || c.draft || !c.hydrated) return c
    changed = true
    return { ...c, hydrated: false }
  })
  return changed ? next : conversations
}

export function mergeConversationMeta(
  existing: Conversation | undefined,
  meta: SessionMeta,
): Conversation {
  const started = existing?.started === true || meta.message_count > 0
  const mapped = conversationFromMeta(
    meta,
    started,
    existing?.legacySkillMigration !== undefined,
  )
  if (!existing || existing.draft) return mapped
  const metadataIsStale =
    existing.serverMetadataUpdatedAt !== undefined &&
    meta.updated_at < existing.serverMetadataUpdatedAt
  const statusIsStale =
    existing.serverStatusUpdatedAt !== undefined &&
    meta.updated_at < existing.serverStatusUpdatedAt
  const merged: Conversation = {
    ...mapped,
    messages: existing.messages,
    hydrated: existing.hydrated,
    history: existing.history,
    // The server names the parked attachments again; keep the chip objects
    // this tab already hydrated (bytes, thumbnail) for the same ids.
    draftAttachments: reconcileDraftAttachments(
      existing.draftAttachments,
      mapped.draftAttachments,
    ),
    serverMetaUpdatedAt: Math.max(
      existing.serverMetaUpdatedAt ?? -Infinity,
      meta.updated_at,
    ),
    updatedAt: Math.max(existing.updatedAt, meta.updated_at),
  }
  if (metadataIsStale) {
    Object.assign(merged, {
      title: existing.title,
      serverTitled: existing.serverTitled,
      titleManual: existing.titleManual,
      projectId: existing.projectId,
      titleBy: existing.titleBy,
      model: existing.model,
      thinkingLevel: existing.thinkingLevel,
      speed: existing.speed,
      modelOptions: existing.modelOptions,
      workingDir: existing.workingDir,
      keepFolder: existing.keepFolder,
      memoryBank: existing.memoryBank,
      systemPrompt: existing.systemPrompt,
      agentProfile: existing.agentProfile,
      harness: existing.harness,
      earlierHarnesses: existing.earlierHarnesses,
      skills: existing.skills,
      legacySkillMigration: existing.legacySkillMigration,
      sessionMetadata: existing.sessionMetadata,
      subagentAppearance: existing.subagentAppearance,
      parentId: existing.parentId,
      parentFunctionCallId: existing.parentFunctionCallId,
      hierarchyResolved: existing.hierarchyResolved,
      depth: existing.depth,
      spawnedBy: existing.spawnedBy,
      serverMetadataUpdatedAt: existing.serverMetadataUpdatedAt,
    })
  }
  if (statusIsStale) {
    merged.status = existing.status
    merged.statusReason = existing.statusReason
    merged.statusFailure = existing.statusFailure
    merged.statusChangedAt = existing.statusChangedAt
    merged.awaitedTurn = existing.awaitedTurn
    merged.serverStatusUpdatedAt = existing.serverStatusUpdatedAt
  }
  // What this tab heard stands in for a session-manager that doesn't say, as
  // long as nothing was written since: that could be another turn.
  if (
    merged.status === existing.status &&
    meta.updated_at === existing.serverMetaUpdatedAt
  )
    merged.statusChangedAt ??= existing.statusChangedAt
  if (existing.statusSince) merged.statusSince = existing.statusSince
  return reconcileLegacySkillMigration(existing, merged)
}

/** Merge the boot-time session list without dropping sessions discovered by
 * a concurrent `session::on-created` event. The list RPC may have been captured
 * before that event, so treating it as a replacement can invalidate the
 * active conversation and send the user back to the local draft. Rows older
 * than the whole page (pages read before a reconnect) stay behind it, so the
 * list keeps its newest first. */
export function mergeSessionListSnapshot(
  previous: Conversation[],
  metas: SessionMeta[],
): Conversation[] {
  // A list read in flight while a conversation was archived still has its
  // tree: those records merge like any other, and `visibleConversations`
  // keeps them off the sidebar (chat-archive §7).
  const drafts = previous.filter((conversation) => conversation.draft)
  const byId = new Map(
    previous.map((conversation) => [conversation.id, conversation]),
  )
  const listed = metas.map((meta) =>
    mergeConversationMeta(byId.get(meta.session_id), meta),
  )
  const listedIds = new Set(listed.map((conversation) => conversation.id))
  const concurrent = previous.filter(
    (conversation) => !conversation.draft && !listedIds.has(conversation.id),
  )
  const oldest = Math.min(...metas.map((meta) => meta.updated_at))
  const isOlder = (conversation: Conversation) =>
    conversation.updatedAt < oldest
  return [
    ...drafts.filter((conversation) => !listedIds.has(conversation.id)),
    ...concurrent.filter((conversation) => !isOlder(conversation)),
    ...listed,
    ...concurrent.filter(isOlder),
  ]
}

/** A fresh reconnect directory row wins unless this same refresh already has
 * a definitive exact not-found/deleted tombstone for the session. */
export function shouldAcceptReconnectDirectoryRow(input: {
  currentGeneration: number
  missingGeneration?: number
}): boolean {
  return input.missingGeneration !== input.currentGeneration
}

export function missingGenerationForDirectoryRefresh(
  tombstone:
    | { lookupGeneration: number; directoryRefreshGeneration: number }
    | undefined,
  refreshGeneration: number,
): number | undefined {
  return tombstone?.directoryRefreshGeneration === refreshGeneration
    ? tombstone.lookupGeneration
    : undefined
}

/** Increment only one panel session's lifecycle token. */
export function bumpSessionWatchEpoch(
  epochs: Map<string, number>,
  sessionId: string,
): number {
  const next = (epochs.get(sessionId) ?? 0) + 1
  epochs.set(sessionId, next)
  return next
}

/** No person's ask in the chat yet. A client-handled command row (`/compact`)
 *  is not one: it starts no turn and does not name the chat. While older
 *  pages are not loaded, the first ask may be in one of them. */
function hasNoAsk(c: Conversation): boolean {
  return (
    c.history?.hasMore !== true &&
    c.messages.every((m) => m.role !== 'user' || m.command === true)
  )
}

export function appendMessageToConversation(
  c: Conversation,
  message: Message,
  now = Date.now(),
): Conversation {
  const existingIndex = c.messages.findIndex((item) => item.id === message.id)
  const existing = existingIndex === -1 ? undefined : c.messages[existingIndex]
  const preservesDurableNotice =
    existing?.role === 'system' &&
    message.role === 'system' &&
    message.provisional === true &&
    existing.provisional !== true
  const messages =
    existingIndex === -1
      ? message.role === 'function-call' && message.pendingApproval
        ? appendWaitingCall(c.messages, message, c.id)
        : [...c.messages, message]
      : preservesDurableNotice
        ? c.messages
        : c.messages.map((item, index) =>
            index === existingIndex ? message : item,
          )
  const next: Conversation = {
    ...c,
    messages,
    updatedAt: now,
  }
  // A typed send starts a harness turn, so mark the session working until
  // `session::on-status-changed` reports back. A client-handled `command` row
  // (`/compact`) starts no turn: flipping it here would leave the session
  // working forever, since no status event will ever clear it.
  const startsTurn = message.role === 'user' && !message.command
  if (startsTurn) {
    next.status = 'working'
    next.statusReason = undefined
    next.statusFailure = undefined
    const { status, statusReason, statusFailure } = c.awaitedTurn ?? c
    next.awaitedTurn = {
      messageId: message.id,
      status,
      statusReason,
      statusFailure,
    }
  }
  // A name the harness or the chat's agent already gave stays.
  const titleBy = c.sessionMetadata?.title_by ?? 'client'
  if (!c.titleManual && titleBy === 'client' && startsTurn && hasNoAsk(c)) {
    next.title = deriveTitle(message.content)
  }
  return next
}

/** See `ConversationsApi.settleUnsentMessage`. A turn the server has reported
 *  since, or that a later message waits for, stays as it is. */
export function withoutUnsentMessage(
  c: Conversation,
  messageId: string,
  { keepRow }: { keepRow: boolean },
): Conversation {
  const awaited = c.awaitedTurn?.messageId === messageId ? c.awaitedTurn : null
  return {
    ...c,
    messages: keepRow
      ? c.messages
      : c.messages.filter((m) => m.id !== messageId),
    ...(awaited
      ? {
          status: awaited.status,
          statusReason: awaited.statusReason,
          statusFailure: awaited.statusFailure,
          awaitedTurn: undefined,
        }
      : {}),
  }
}

export interface ConversationsApi extends DraftSync {
  /** The sidebar's conversations (an archived conversation's sessions left
   * out, chat-archive §7). */
  conversations: Conversation[]
  /** Every conversation this client holds, archived ones included: what a
   * pinned panel shows. */
  conversationRecords: Conversation[]
  /** The archive the engine keeps, and moving chats in and out of it. */
  archivedConversations: ArchivedConversations
  /** Settling chats; `Conversation.settled` says which are. */
  settling: ChatSettling
  /** Putting chats to sleep; `Conversation.snoozed` says which are. */
  snoozing: ChatSnoozing
  /** Groups of chats; `Conversation.chatGroup` says who is in which. */
  grouping: ChatGrouping
  /** The pinned chats, where the engine keeps them. */
  pinning: ChatPinning
  /** What of the chats was read. */
  reading: ChatReading
  /** The groups that new chats join once they are sent. */
  draftGroups: DraftGroups
  activeId: string | null
  active: Conversation | null
  /** Current engine connection, used to avoid presenting cached work as live. */
  connectionState: IIIConnectionState
  conversationsLoading: boolean
  conversationsError: string | null
  conversationLoadErrors: Readonly<Record<string, string>>
  retryConversations: () => void
  /** The chats past the end of the list. */
  olderConversations: OlderConversations
  /** Exact session ids confirmed absent/deleted by session-manager. */
  missingConversationIds: ReadonlySet<string>
  createNew: (draft?: NewDraft) => string
  /**
   * Drop what a chat holds unsent, text and files: an unsent chat goes with
   * it, a started one keeps an empty composer. `undo` brings it back, `commit`
   * lets go of the rest. `null` when there is nothing unsent in it.
   */
  discardDraft: (id: string) => {
    undo: () => void
    commit: () => void
    /** The blank chat that took its place, when it was the open one. */
    replacement: string | null
  } | null
  /** A chat's first message is on its way: its words stay kept until then. */
  beginFirstSend?: (id: string) => void
  /** It didn't go out. Call it once the composer is empty, before it is filled again. */
  endFirstSend?: (id: string) => void
  /**
   * Bring back an unsent draft under its own id (a column of the shared layout shows it, but this browser never
   * had it, or lost it in a reload): local only, materialised on its first send like any draft. Not selected.
   */
  restoreDraft: (id: string, draft: { text: string; title?: string }) => void
  /** Put an unsent chat into the list, not selected; one that is there only
      takes its title. */
  addDraft: (draft: Conversation) => void
  /** As of now: false for one that was just deleted. */
  hasConversation: (id: string) => boolean
  select: (id: string) => void
  /** Keep one session hydrated and subscribed while a chat panel is mounted. */
  watchConversation: (id: string) => () => void
  rename: (id: string, title: string) => void
  /**
   * Save "Conversation details" (chat-projects §1.3.5): one
   * `session::patch-meta` (or a `set-meta` on an older engine) for the name
   * and the settings, then `harness::projects::assign` when
   * the project changed. Rejects with the engine's error.
   */
  saveDetails: (id: string, draft: ConversationDetailsDraft) => Promise<void>
  /**
   * A conversation's Claude Code account (chat-projects §4.3.4): an account
   * id pins it, `"global"` follows the global, null goes back to its
   * project's. One `session::patch-meta` of `claude_account` alone, never a
   * `set-meta`; the local conversation follows, and comes back on a refusal.
   */
  setClaudeAccount: (id: string, account: string | null) => Promise<void>
  /** Move a conversation (and its subagents and sidechats) to a project, or `none`. */
  moveToProject: (id: string, projectId: string) => Promise<void>
  /** Several at once; ones this list doesn't hold are moved as well. */
  moveChatsToProject: (
    ids: readonly string[],
    projectId: string,
  ) => Promise<void>
  remove: (id: string, options?: DeleteSessionTreeOptions) => Promise<void>
  setModel: (id: string, model: ModelId) => void
  /**
   * What an unsent chat from another engine starts with here. A default, not
   * the person's pick: neither the last model nor the saved folders learn it.
   */
  startArrived: (
    id: string,
    start: { model?: ModelId; workingDir?: string },
  ) => void
  /** Persist this session's reasoning effort and remember it for new chats. */
  setThinkingLevel: (id: string, level: ThinkingLevel) => void
  /** Persist this session's inference speed and remember it for new chats. */
  setSpeed: (id: string, speed: SpeedLevel) => void
  /** Persist what this session chose for its model beside effort and speed;
   *  `undefined` as if nothing ever was. */
  setModelOptions: (
    id: string,
    options: ProviderOptionSelection[] | undefined,
  ) => void
  /** Point this chat at a named memory bank (null = worker default). */
  setMemoryBank: (id: string, memoryBank: string | null) => void
  /**
   * Merge keys another surface owns (a worker's composer control) into the
   * session metadata; an `undefined` value removes the key. Console-owned
   * keys are rebuilt from the conversation on every write, so a patch cannot
   * touch them.
   */
  setSessionMetadata: (id: string, patch: Record<string, unknown>) => void
  /** This chat's system prompt, chosen on the new-session screen. */
  setSystemPrompt: (id: string, systemPrompt: SystemPromptState) => void
  /** Select or clear the Directory agent profile frozen onto this session. */
  setAgentProfile: (
    id: string,
    agentProfile: AgentProfileSnapshot | undefined,
    options?: AgentProfileChangeOptions,
  ) => void
  setSkills: (id: string, skills: string[] | undefined) => void
  /**
   * The harness a chat runs on, with the model it starts on there (that
   * harness's list). On a draft it is the person's pick. On a started chat
   * it mirrors a `harness::switch` that succeeded: a new harness clears
   * `model`, `thinkingLevel` and `speed`, and `model` only fills an empty
   * choice. Local only: nothing is written to the server, `legacyHarness`
   * stays, and a repeat (or the metadata event of the switch) changes
   * nothing. `picked`: the person chose it, so the default for new chats
   * lets it be.
   */
  setHarness: (
    id: string,
    harness: string,
    model?: ModelId | null,
    picked?: boolean,
  ) => void
  /**
   * Put an unsent chat nobody touched on the model new chats start on; null
   * takes one that was on it back to the model used last. `byPerson`: they
   * asked for this one, so it stays.
   */
  seatNewChat: (
    id: string,
    start: NewChatStart | null,
    byPerson?: boolean,
  ) => void
  /** Per-session working directory; null clears a scope that is no longer usable. */
  /**
   * `remember: false` keeps `dir` out of the recent folders: a worktree is
   * one chat's. `keep` starts a draft in `dir` as it is (`keepFolder`),
   * `ownWorktree` in a worktree made from it.
   */
  setWorkingDir: (
    id: string,
    dir: string | null,
    opts?: { remember?: boolean; keep?: boolean; ownWorktree?: boolean },
  ) => void
  /**
   * Seed a draft's working dir with the stack default: patches state only
   * while the chat is still a draft with no dir (an explicit pick or a
   * materialised session wins), and deliberately skips the recent-projects
   * list and the re-scope transcript notice — it is a default, not a choice.
   * `awaits`: the project that is being cloned to `dir`.
   */
  prefillWorkingDir: (id: string, dir: string, awaits?: string) => void
  /**
   * Start a draft with no project: clears its folder and keeps the
   * last-used one from being pre-filled. Ignored once the chat has started.
   */
  chooseNoProject: (id: string) => void
  appendMessage: (id: string, message: Message) => void
  updateMessage: (
    id: string,
    messageId: string,
    patch: MessagePatch | ((message: Message) => MessagePatch),
  ) => void
  /**
   * This message's send failed: the chat stops waiting for its turn, and its
   * row leaves the thread unless the message may have arrived (`keepRow`).
   */
  settleUnsentMessage: (
    id: string,
    messageId: string,
    options: { keepRow: boolean },
  ) => void
  compactConversation: (id: string, marker: Message) => void
  /**
   * Fetch the page of history above the loaded window and put it in front.
   * One load per conversation at a time; a call while one is in flight is a
   * no-op. `untilEntryId` widens the page back to that entry's block (a deep
   * link into history) — the server sizes it, there is no client cap. When
   * the anchor is no longer on the active path the conversation is marked
   * un-hydrated and the ordinary re-hydration reloads from the top.
   */
  loadOlderMessages: (
    id: string,
    opts?: { untilEntryId?: string },
  ) => Promise<void>
  /**
   * Fetch whole entries for placeholders a paged read left behind ("show
   * all" on a collapsed group, or a call a renderer must draw while
   * collapsed) and swap them in place. Ids already in flight for the
   * conversation are not requested twice; the caller still waits on them.
   * Resolves `true` once every id landed, `false` when any read failed.
   * `closed`: for rows that stay closed, a long result may come as its brief.
   */
  loadActivityEntries: (
    id: string,
    entryIds: string[],
    opts?: { closed?: boolean },
  ) => Promise<boolean>
  /**
   * Materialise a draft conversation in session-manager before the first
   * send (idempotent). `titleHint` seeds the session title from the prompt.
   */
  ensureSession: (
    id: string,
    titleHint?: string,
    start?: SessionStart,
  ) => Promise<void>
  /**
   * Record the composer's live text for a conversation. Kept in a ref (no
   * re-render per keystroke) and, for server-backed sessions, persisted via
   * the debounced event-silent `session::set-draft` so a page refresh
   * restores what the user was typing.
   */
  setDraftText: (id: string, text: string) => void
  /** An unsent new chat's words are on another engine now: nothing here may
   *  bring them back. Called while the page goes. */
  letGoOfDraft: (id: string, text: string) => void
  /**
   * Save the draft now, not a moment later; answers whether it is saved.
   * `next`: what it is about to become, so that it is safe before the
   * composer shows it. `onWords`: the session has its words, before the files
   * that still upload.
   */
  saveDraftNow: (
    id: string,
    next?: { text: string; attachments: Attachment[] },
    onWords?: () => void,
  ) => Promise<boolean>
  /**
   * Keeps a message in the saved draft, ahead of what is typed, while it waits
   * for the harness: a reload would lose it. The composer doesn't show it.
   * Call the result once it is on its way, or back in the composer.
   */
  keepUntilSent: (
    id: string,
    message: { text: string; attachments: Attachment[] },
  ) => () => void
  /**
   * The composer text to seed when (re)opening a conversation: what this tab
   * last recorded via `setDraftText`, else the server-restored
   * `SessionMeta.draft`. `undefined` when there is nothing to restore.
   */
  getDraftText: (id: string) => string | undefined
  /**
   * Record the composer's live attachment chips for a conversation, with why
   * they changed. Kept per conversation like the text (the same `Attachment`
   * objects, `File` included, so an image keeps its thumbnail across a
   * switch). For server-backed sessions the chips are also uploaded
   * (`session::put-attachment`) and parked with the draft through the same
   * debounced `session::set-draft` save as the text; a chip the user removed
   * releases its stored bytes.
   */
  setDraftAttachments: (
    id: string,
    attachments: Attachment[],
    change?: DraftAttachmentChange,
  ) => void
  /**
   * The chips to seed the composer with when (re)opening a conversation:
   * what this tab last recorded via `setDraftAttachments`, else the
   * server-restored `SessionMeta.draft_attachments`. `undefined` when there
   * is nothing to restore.
   */
  getDraftAttachments: (id: string) => Attachment[] | undefined
  /**
   * The files of a message about to be stored. One whose upload the draft had
   * started comes back with that upload's id, once it is done, so the send
   * does not store it a second time.
   */
  takeDraftUploads: (attachments: Attachment[]) => Promise<Attachment[]>
  /**
   * Resolves once every draft on this page, with its files, is with its
   * session (only `chat`'s, if given). Rejects, with why, when one can't be.
   */
  saveDrafts: (chat?: string) => Promise<void>
}

/**
 * @param catalogKeysForValidation When set, non-matching `conversation.model`
 *   values are rewritten to the first key (catalog load / migration);
 *   `catalogReady` gates it so a stale placeholder catalog can't clobber picks.
 * @param serverEnabled Wire the store to session-manager (real backend only).
 */
/** Live entry upsert captured while a hydration fetch was in flight. */
export type HydrationUpsert = { item: TranscriptItem; updated: boolean }

export interface HydrationRun {
  cancelled: boolean
  connectionEpoch: number
  watchEpoch: number
  upserts: HydrationUpsert[]
}

/** Invalidate reads issued on an older connection before starting fresh
 * post-reconnect hydration for the same mounted panels. */
export function cancelHydrationRunsForSessions(
  sessionIds: readonly string[],
  runs: Map<string, HydrationRun>,
  buffers: Map<string, HydrationUpsert[]>,
): void {
  for (const sessionId of sessionIds) {
    const run = runs.get(sessionId)
    if (run) run.cancelled = true
    runs.delete(sessionId)
    buffers.delete(sessionId)
  }
}

/** Fold a hydration read together with what the live feed did meanwhile:
    replay the buffered upserts on top (same entry id → live wins, the
    fetched snapshot predates them), then keep what the read did not return.
    Without the replay, an update landing mid-fetch is clobbered by the older
    snapshot and `hydrated: true` pins it stale.

    Live rows are matched to the read by ENTRY, never by segment id: a tail
    page elides the inside of a run and drops its thinking blocks, so the
    same call sits at a different block index on each side (`e_x:2` live,
    `e_x:1` on the page). Matching ids used to re-append every shifted call
    card after the final answer. An entry the page holds is the page's —
    unless the page's copy is an elided placeholder and the live copy is
    whole, which keeps content already on screen instead of a stub that
    needs a range read to come back. Entries the page lacks (local notices,
    a `/compact` row the harness has not recorded yet, a provisional failure
    card whose durable record never landed, rows that landed after the page
    was cut) keep their place:
    each is inserted right after the row it followed in the window (`order`,
    default `live`), or before the row it preceded. Appending them used to
    pull every such row down to the bottom again on each re-hydration, so an
    old failure card and compaction notice sat under all newer messages.

    A call that waits for a person is one row: see `keepCalls`. */
export function mergeHydratedTranscript(
  fetched: Message[],
  live: Message[],
  upserts: HydrationUpsert[],
  opts: { sessionId: string; working: boolean },
  order: Message[] = live,
): Message[] {
  let messages = fetched
  const parents = new Map<string, string>()
  for (const { item } of upserts)
    if (item.parent_id) parents.set(item.entry_id, item.parent_id)
  for (const u of upserts) {
    messages = inChainOrder(
      applyEntryUpsert(messages, u.item, {
        sessionId: opts.sessionId,
        streaming: u.updated ? opts.working : undefined,
        working: opts.working,
      }),
      u.item.entry_id,
      parents,
    )
  }
  const calls = keepCalls(messages, live, opts.sessionId)
  messages = calls.messages
  const liveByEntry = new Map<string, Message[]>()
  for (const m of live) {
    if (calls.joined.has(m.id)) continue
    const entryId = entryIdOfMessage(m.id)
    const rows = liveByEntry.get(entryId)
    if (rows) rows.push(m)
    else liveByEntry.set(entryId, [m])
  }
  // Not a row that was kept below and only misses its result: it has its input.
  const isPlaceholder = (m: Message) =>
    m.role === 'function-call' && m.unloaded === true && m.input === undefined
  // Window order of entries, for anchoring rows the page does not hold.
  const windowEntries: string[] = []
  for (const m of order) {
    const entryId = entryIdOfMessage(m.id)
    if (windowEntries[windowEntries.length - 1] !== entryId) {
      windowEntries.push(entryId)
    }
  }
  for (const [entryId, rows] of liveByEntry) {
    const first = messages.findIndex((m) => belongsToEntry(m.id, entryId))
    if (first === -1) {
      messages = insertAtWindowPosition(messages, rows, entryId, windowEntries)
      continue
    }
    const pageElided = messages.some(
      (m) => belongsToEntry(m.id, entryId) && isPlaceholder(m),
    )
    if (!pageElided || rows.some(isPlaceholder)) continue
    // The page may know what the window missed: that a held call is over, or
    // that its result has changed. The result is not on the page, so the row asks for it once it is opened.
    const paged = new Map(
      messages.flatMap((m) =>
        m.role === 'function-call' &&
        m.functionCallId &&
        belongsToEntry(m.id, entryId)
          ? [[m.functionCallId, m] as const]
          : [],
      ),
    )
    const kept = rows.map((m) => {
      if (m.role !== 'function-call') return m
      const page = paged.get(m.functionCallId ?? '')
      if (!page?.unloaded || page.resultEntryId === undefined) return m
      if (isCallSettled(m) && !isOutdated(m, page)) return m
      return {
        ...m,
        running: false,
        pendingApproval: false,
        unloaded: true,
        output: undefined,
        brief: page.brief,
        resultEntryId: page.resultEntryId,
        resultRevision: page.resultRevision,
        failed: page.failed,
      }
    })
    messages = [
      ...messages.slice(0, first),
      ...kept,
      ...messages.slice(first).filter((m) => !belongsToEntry(m.id, entryId)),
    ]
  }
  // The page never knows how long a thought took; the window may have timed
  // it while it streamed (`timeThought`). Keep that through the re-read.
  const liveThoughts = new Map<string, ThoughtMessage>()
  for (const m of live) if (m.role === 'thought') liveThoughts.set(m.id, m)
  if (liveThoughts.size === 0) return messages
  return messages.map((m) => {
    const prior = m.role === 'thought' ? liveThoughts.get(m.id) : undefined
    return prior && m.role === 'thought' ? timeThought(m, prior) : m
  })
}

/** Insert `rows` (all of entry `entryId`, absent from `messages`) where the
    window had them: after the nearest earlier window entry `messages` holds,
    else before the nearest later one, else at the end. */
function insertAtWindowPosition(
  messages: Message[],
  rows: Message[],
  entryId: string,
  windowEntries: readonly string[],
): Message[] {
  const at = windowEntries.lastIndexOf(entryId)
  if (at !== -1) {
    for (let i = at - 1; i >= 0; i--) {
      const anchor = windowEntries[i]
      let last = -1
      for (let j = messages.length - 1; j >= 0; j--) {
        if (belongsToEntry(messages[j].id, anchor)) {
          last = j
          break
        }
      }
      if (last !== -1) {
        return [
          ...messages.slice(0, last + 1),
          ...rows,
          ...messages.slice(last + 1),
        ]
      }
    }
    for (let i = at + 1; i < windowEntries.length; i++) {
      const anchor = windowEntries[i]
      const next = messages.findIndex((m) => belongsToEntry(m.id, anchor))
      if (next !== -1) {
        return [...messages.slice(0, next), ...rows, ...messages.slice(next)]
      }
    }
  }
  return [...messages, ...rows]
}

export function markDurableStarted(
  c: Conversation,
  turnEstablished: boolean,
): Conversation {
  return {
    ...c,
    started: true,
    legacySkillMigration:
      turnEstablished && c.legacySkillMigration?.state === 'candidate'
        ? undefined
        : c.legacySkillMigration,
  }
}

/** Where a hydration page ends at the top (see `Conversation.history`). */
export type HydrationPage = NonNullable<Conversation['history']>

/**
 * Fold a (re-)hydration page into what the window already holds.
 *
 * The first read has nothing above the page. A re-read (reconnect, a
 * `hydrated: false` reset) does: pages the reader scrolled up into, which
 * the newest page does not cover. When the page's oldest entry is already in
 * the window, everything above it is those older pages — keep them and
 * replace from there, so a reconnect does not throw away a long scroll.
 * When it is not, the window and the page do not overlap (many blocks
 * landed while offline, or the leaf moved to another branch): durable rows
 * are dropped rather than shown with a gap — scrolling up reloads them — and
 * only local rows (uid-based notices) survive the replay. An empty page has
 * no durable truth to assert, so everything stays, as before paging.
 *
 * `history` follows the same split: kept pages keep their anchor, a fresh
 * window takes the page's.
 */
export function rehydrateTranscript(
  conversation: Conversation,
  fetched: Message[],
  page: HydrationPage,
  upserts: HydrationUpsert[],
  opts: { sessionId: string; working: boolean },
): { messages: Message[]; history: HydrationPage } {
  const existing = conversation.messages
  const oldest = page.oldestEntryId
  const boundary = oldest
    ? existing.findIndex((m) => belongsToEntry(m.id, oldest))
    : -1
  const kept = boundary === -1 ? [] : existing.slice(0, boundary)
  const live =
    boundary !== -1
      ? existing.slice(boundary)
      : oldest
        ? existing.filter((m) => !m.id.startsWith('e_'))
        : existing
  const messages = mergeHydratedTranscript(
    [...kept, ...fetched],
    live,
    upserts,
    opts,
    existing,
  )
  const history: HydrationPage =
    kept.length > 0 && conversation.history
      ? {
          hasMore: conversation.history.hasMore,
          ...(conversation.history.oldestEntryId
            ? { oldestEntryId: conversation.history.oldestEntryId }
            : {}),
        }
      : {
          hasMore: page.hasMore,
          ...(page.oldestEntryId ? { oldestEntryId: page.oldestEntryId } : {}),
        }
  return { messages, history }
}

/** Whether the chat went back while this window didn't listen: the page has the entry
 * of it, and the window doesn't. Its other messages may be of the way that was left. */
function wentBackMeanwhile(
  conversation: Conversation,
  items: TranscriptItem[],
): boolean {
  const customType = ({ custom, message }: TranscriptItem) =>
    custom?.custom_type ??
    (message?.role === 'custom' ? message.custom_type : undefined)
  return items.some(
    (item) =>
      customType(item) === WENT_BACK_CUSTOM_TYPE &&
      !conversation.messages.some((m) => m.id === item.entry_id) &&
      conversation.messages.some((m) => m.id.startsWith('e_')),
  )
}

/**
 * @param page Where the read ended at the top. Absent for a full read (the
 *   fallback against a session-manager without `session::messages-tail`),
 *   which by definition has nothing above it.
 */
export function mergeHydratedConversation(
  conversation: Conversation,
  items: TranscriptItem[],
  upserts: HydrationUpsert[],
  page: HydrationPage = { hasMore: false },
): Conversation {
  if (conversation.wayChanged || wentBackMeanwhile(conversation, items)) {
    const { wayChanged: _, history: __, ...rest } = conversation
    // Only what this window says itself stays, such as a notice.
    const messages = rest.messages.filter((m) => !m.id.startsWith('e_'))
    return mergeHydratedConversation(
      { ...rest, messages },
      items,
      upserts,
      page,
    )
  }
  const working = conversation.status === 'working'
  const started =
    conversation.started === true || items.length > 0 || upserts.length > 0
  const { messages, history } = rehydrateTranscript(
    conversation,
    transcriptToMessages(items, conversation.id, { working }),
    page,
    upserts,
    { sessionId: conversation.id, working },
  )
  const hydrated: Conversation = {
    ...conversation,
    messages,
    history,
    started,
    hydrated: true,
  }
  const turnEstablished =
    items.some((item) => item.message?.role === 'assistant') ||
    upserts.some(({ item }) => item.message?.role === 'assistant') ||
    hydrated.messages.some((message) => message.role === 'assistant')
  if (started) return markDurableStarted(hydrated, turnEstablished)
  if (hydrated.legacySkillMigration?.state === 'candidate') {
    return finalizeLegacySkillMigration(hydrated)
  }
  return hydrated.legacySkillMigration?.state === 'ready'
    ? hydrated
    : { ...hydrated, legacySkillMigration: { state: 'empty' } }
}

/** A failed transcript read is still a terminal hydration outcome. Keep the
 * live/optimistic snapshot accumulated in memory so the chat can render it
 * instead of remaining in the initializing state indefinitely. */
export function completeFailedHydration(c: Conversation): Conversation {
  return c.hydrated ? c : { ...c, hydrated: true }
}

/** Remembered once the worker has answered that it lacks the paging reader,
 *  so every later hydration goes straight to the full read. */
let tailReaderUnavailable = false

// A lost response must reach the hydration retry path promptly even while the
// socket stays connected. The SDK's 30s default leaves the chat loading until
// then; use a shorter deadline for these interactive, read-only requests.
const HYDRATION_READ_TIMEOUT_MS = 5_000

/** The models of a catalogue signature; null while there is none. */
const offeredNow = (catalogSig: string): ReadonlySet<string> | null =>
  catalogSig ? new Set(catalogSig.split('\u0001')) : null

/**
 * The model a new chat starts on: the person's last pick while the catalog
 * still offers it, else the provider-declared default, else the router's
 * first model. Before the catalog is known (`valid` null) the last pick is
 * trusted; the catalog migration corrects it once the catalog lands.
 */
export function startingModel(
  lastModel: ModelId | null,
  valid: ReadonlySet<string> | null,
  preferredModel: ModelId | null,
  firstCatalogKey: ModelId | null,
): ModelId | null {
  if (lastModel && (valid === null || valid.has(lastModel))) return lastModel
  return preferredModel ?? firstCatalogKey ?? lastModel
}

/**
 * The model a draft on another harness starts on, from that harness's own
 * list: `startingModel`'s order, and never a model the list does not hold.
 * `null` while the list on hand was read for a different harness.
 */
export function harnessStartingModel(
  listHarness: string | null,
  harness: string,
  lastModel: ModelId | null,
  catalogKeys: readonly string[],
  preferredModel: ModelId | null,
): ModelId | null {
  if (listHarness !== harness) return null
  const pick = startingModel(
    lastModel,
    new Set(catalogKeys),
    preferredModel,
    catalogKeys[0] ?? null,
  )
  return pick && catalogKeys.includes(pick) ? pick : null
}

/**
 * The page a chat opens on: the newest `limit` blocks.
 * A session-manager that predates `session::messages-tail` answers
 * `function_not_found`; the console then reads the whole transcript as it
 * always did and reports nothing above it, so an old worker keeps working
 * with the old (unpaged) behaviour.
 */
async function fetchHydrationPage(
  sessionId: string,
  {
    limit = TRANSCRIPT_TAIL_PAGE_LIMIT,
    timeoutMs = HYDRATION_READ_TIMEOUT_MS,
  } = {},
): Promise<{ items: TranscriptItem[]; page: HydrationPage }> {
  if (!tailReaderUnavailable) {
    try {
      const tail = await fetchTranscriptTail(sessionId, {
        limit,
        briefResults: briefFunctions(),
        timeoutMs,
      })
      return {
        items: tail.items,
        page: {
          hasMore: tail.hasMore,
          ...(tail.oldestEntryId ? { oldestEntryId: tail.oldestEntryId } : {}),
        },
      }
    } catch (err) {
      if (!isMissingFunctionError(err)) throw err
      tailReaderUnavailable = true
      if (import.meta.env.DEV) {
        console.warn(
          '[conversations] session::messages-tail is not registered; reading whole transcripts (older session-manager)',
        )
      }
    }
  }
  const items = await fetchTranscript(sessionId, {
    timeoutMs,
  })
  return { items, page: { hasMore: false } }
}

/** chat-archive §7: open a conversation the way a link (`@session`) asks
 * for it. An active one is selected, and the panes that follow the active
 * chat show it. An archived one is not in the list a selection resolves
 * against, so it opens in a panel of its own, by id: at once when this
 * client holds it, or when the read the selection starts finds it archived
 * (the active chat then goes back to the one before). */
export function useConversationOpener(input: {
  conversations: readonly Conversation[]
  conversationRecords: readonly Conversation[]
  activeId: string | null
  select: (sessionId: string) => void
  openInPanel: (sessionId: string) => void
}): (sessionId: string) => void {
  const { conversations, conversationRecords } = input
  const latest = useRef(input)
  latest.current = input
  const requestRef = useRef<{ id: string; previous: string | null } | null>(
    null,
  )
  const archived = useMemo(() => {
    const listed = new Set(conversations.map((c) => c.id))
    return new Set(
      conversationRecords
        .filter((c) => !c.draft && !listed.has(c.id))
        .map((c) => c.id),
    )
  }, [conversations, conversationRecords])
  const archivedRef = useRef(archived)
  archivedRef.current = archived
  useEffect(() => {
    const request = requestRef.current
    if (!request) return
    if (conversations.some((c) => c.id === request.id)) {
      requestRef.current = null
      return
    }
    // A selection made while the read was out (the sidebar, another link)
    // wins: the link's chat no longer takes the panel or moves the active one.
    if (latest.current.activeId !== request.id) {
      requestRef.current = null
      return
    }
    if (!archived.has(request.id)) return
    requestRef.current = null
    if (request.previous && request.previous !== request.id)
      latest.current.select(request.previous)
    latest.current.openInPanel(request.id)
  }, [archived, conversations])
  return useCallback((sessionId: string) => {
    const id = sessionId.trim()
    if (!id) return
    if (archivedRef.current.has(id)) {
      requestRef.current = null
      latest.current.openInPanel(id)
      return
    }
    requestRef.current = { id, previous: latest.current.activeId }
    latest.current.select(id)
  }, [])
}

/** A held chat's title is newer here than where its mentions read it: a rename
 * reaches them with the next render only. */
function tellMentionsOfDelete(held: readonly Conversation[], id: string) {
  const chat = held.find((conversation) => conversation.id === id)
  const label = chat && chatMentionViews([chat]).get(id)?.label
  mentionDeleted('session', id, label)
}

export function useConversations(
  catalogKeysForValidation?: readonly string[],
  catalogReady?: boolean,
  serverEnabled?: boolean,
  /** Provider-declared starting model (`provider::id`), when one is known. */
  preferredModel: ModelId | null = null,
): ConversationsApi {
  const catalogSig =
    catalogKeysForValidation && catalogKeysForValidation.length > 0
      ? [...catalogKeysForValidation].sort().join('\u0001')
      : ''
  /** The router's first model: the fallback when no provider declares one. */
  const firstCatalogKey = catalogKeysForValidation?.[0] ?? null

  const [conversations, setConversations] = useState<Conversation[]>(() => {
    /* The unsent chats this browser keeps come back as they were. Unless the
       person was in one of them, a blank draft leads, so the chat surface
       always has something to render. Done in the initializer so StrictMode's
       double-invoke can't create two. */
    const initialOffers = offeredNow(catalogSig)
    const blank = emptyConversation(
      loadLastModel(initialOffers),
      loadLastThinkingLevel(initialOffers) ?? DEFAULT_THINKING_LEVEL,
      undefined,
      loadLastSpeed() ?? DEFAULT_SPEED,
    )
    // Chats whose first message a reload stopped on the way, or that could
    // not start: each with its own words, and what was typed there since.
    const records = loadUnsentChats()
    const held = heldMessages().map(({ chatId, text, choices, returned }) => {
      const record = records.find((chat) => chat.id === chatId)
      const since = record?.text ?? loadDraftText(chatId)
      return {
        ...(record ? unsentConversation(blank, record) : blank),
        ...choices,
        id: chatId,
        draftText:
          returned || since === text
            ? text
            : [text, since].filter(Boolean).join('\n\n'),
      }
    })
    const unsent = records
      .filter(({ id }) => !held.some((chat) => chat.id === id))
      .map((chat) => withPick(unsentConversation(blank, chat), chat.id))
    const kept = [...unsent, ...held]
    const legacy = loadLegacyUnsentText()
    if (legacy) {
      // One from before each chat kept its own place went by the last pick.
      const noProject = loadNewChatNoProject() || undefined
      return [
        withPick({ ...blank, draftText: legacy, noProject }, NEW_CHAT),
        ...kept,
      ]
    }
    const open = loadActiveId()
    return held.length > 0 || unsent.some((c) => c.id === open)
      ? kept
      : [blank, ...kept]
  })
  const conversationsRef = useRef(conversations)
  conversationsRef.current = conversations
  /** Deleted here: none of them comes back with a late answer or event. */
  const deletedRef = useRef(new Set<string>())
  // A chat's own window is on that chat, and leaves the main window's alone.
  const [activeId, setActiveId] = useState<string | null>(
    () => chatWindowSession() ?? loadActiveId(),
  )
  const interimModelRef = useRef<ModelId | null>(null)
  // Every model this page has seen offered: one missing from a later read
  // belongs to a provider that is restarting, not one that is gone.
  const offeredModelsRef = useRef(new Set<ModelId>())
  const [connectionState, setConnectionState] = useState<IIIConnectionState>(
    serverEnabled ? 'connecting' : 'connected',
  )
  const [conversationsLoading, setConversationsLoading] = useState(
    Boolean(serverEnabled),
  )
  const [conversationsError, setConversationsError] = useState<string | null>(
    null,
  )
  const [conversationLoadErrors, setConversationLoadErrors] = useState<
    Record<string, string>
  >({})
  const [refreshRevision, setRefreshRevision] = useState(0)
  const [transcriptSubscriptionErrors, setTranscriptSubscriptionErrors] =
    useState<Record<string, string>>({})
  const transcriptSubscriptionFailuresRef = useRef(new Set<string>())
  const clearConversationLoadError = useCallback((id: string) => {
    setConversationLoadErrors((current) => {
      if (!(id in current)) return current
      const next = { ...current }
      delete next[id]
      return next
    })
  }, [])
  const [hydrationEpoch, setHydrationEpoch] = useState(0)
  const hydrationEpochRef = useRef(0)
  // The revision wakes effects after a same-commit unwatch -> watch, while
  // the per-session epochs ensure mounting panel B never tears down panel A.
  const [watchLifecycleRevision, setWatchLifecycleRevision] = useState(0)
  const watchLifecycleEpochsRef = useRef(new Map<string, number>())
  const [watchedSessionIds, setWatchedSessionIds] = useState<string[]>([])
  const [missingSessionIds, setMissingSessionIds] = useState<string[]>([])
  const watchCountsRef = useRef(new Map<string, number>())
  const visibleSessionIdsRef = useRef<string[]>([])
  const sessionMetaLookupGenerationRef = useRef(new Map<string, number>())
  const missingSessionLookupGenerationRef = useRef(
    new Map<
      string,
      { lookupGeneration: number; directoryRefreshGeneration: number }
    >(),
  )
  const sessionMetaLookupTimersRef = useRef(
    new Map<string, ReturnType<typeof setTimeout>>(),
  )
  const directoryRefreshGenerationRef = useRef(0)
  /** Archived roots, parent links and archive times (chat-archive §7):
   * what the sidebar hides; `archiveVersion` follows its `version`. */
  const archiveRef = useRef(emptyArchiveKnowledge())
  const [archiveVersion, setArchiveVersion] = useState(0)
  const hadConnectionRef = useRef(false)
  /** The connection was lost, and names were not read again since. */
  const renamesMissedRef = useRef(false)
  /** Where the person put their chats: told of every read and event. */
  const places = useChatPlaces()
  /** Set by `useChatPlacement` below, for the events above it. */
  const sleepsThroughRef = useRef<(event: StatusChangedEvent) => boolean>(
    () => false,
  )
  const [listReads, setListReads] = useState(0)
  /** Set by `useArchivedConversations` below, for the effects above it. */
  const archiveOutweighsRef = useRef(
    (_id: string, _heard: boolean): boolean => false,
  )
  const archiveReadFromTopRef = useRef((): ReadonlySet<string> => new Set())
  /** An archived chat, or one below it, that stays open: archived here while
   * it was, or opened from the archive. One archived elsewhere hands over to
   * another chat. */
  const [openArchivedId, setOpenArchivedId] = useState<string | null>(null)
  /** The last id the reconnect pass read (`nextRevalidationBatch`). */
  const revalidatedAfterRef = useRef<string | null>(null)
  /** Everything that changed before this cursor is on the client; null when
   *  that is not known, and a reconnect reads the list anew. */
  const changesCursorRef = useRef<string | null>(null)
  /** When that cursor was asked for, by this clock. */
  const changesAskedAtRef = useRef(0)
  /** Sessions held that the last list left out and nobody has read since. The
   *  cursor doesn't stand for them: each reconnect reads the next ones. */
  const owedReadsRef = useRef(new Set<string>())
  /** Deletes seen, counted, and the count at each deleted id: a read begun
   * before a delete never brings that session back, whatever a directory
   * refresh did to its tombstone since. */
  const deletesRef = useRef({ count: 0, at: new Map<string, number>() })
  // A chat's own window waits for its chat, whatever the list has first.
  const pendingSelectIdRef = useRef<string | null>(chatWindowSession())
  const pendingCompletionBellRef = useRef(
    new Map<string, PendingCompletionBell>(),
  )

  /** Highest seen `message-updated` revision per (session, entry). */
  const revisionsRef = useRef(new Map<string, Map<string, number>>())

  /** Upserts received while a hydration fetch is in flight; replayed over
      the fetched snapshot so the older read can't clobber a newer entry. */
  const hydrationBuffersRef = useRef(new Map<string, HydrationUpsert[]>())
  const hydrationRunsRef = useRef(new Map<string, HydrationRun>())
  /** Chats that show though one above them couldn't be read: that they are in
      the list says nothing about what is above them. */
  const unsureAncestryRef = useRef(new Set<string>())
  const hydrationRetryTimersRef = useRef(
    new Map<string, ReturnType<typeof setTimeout>>(),
  )
  const transcriptSubscriptionsRef = useRef(new Map<string, () => void>())
  const transcriptSubscriptionEpochsRef = useRef(new Map<string, number>())

  /* ── Composer drafts (SessionMeta.draft) ──────────────────────────────
     The live editor text lives in refs — one map entry per conversation —
     so keystrokes never re-render the conversation tree. Server persistence
     is debounced through the event-silent `session::set-draft` (see
     `setDraftText` below); reads fall back to the meta-restored
     `conversation.draftText`, so the in-tab value (which knows about sends
     and edits) always wins over the boot snapshot. */
  const draftTextsRef = useRef(new Map<string, string>())
  /** Set below, for `ensureSession`, which stands before what it needs. */
  const saveNewDraftRef = useRef<
    ((id: string, seed: string | undefined) => void) | null
  >(null)
  /** Set by `useUnsentChats` below, for the effects above it. */
  const isWrittenRef = useRef<(c: Conversation) => boolean>(() => false)
  const letUnsentGoRef = useRef<(id: string) => void>(() => {})
  /** Drafts whose model this page chose because nobody had yet. */
  const seatedRef = useRef(new Set<string>())
  /* The chips, same idea: one live list per conversation, so the composer is
     re-seeded with the very objects it held (a `File` and its thumbnail are
     not persisted anywhere else). For server-backed sessions each chip is
     uploaded as it lands and the parked list is saved with the text. */
  const draftAttachmentsRef = useRef(createDraftAttachmentStore())
  /** Per-session tail of the chip uploads, so two attach gestures in a row
      store their files one at a time and the list is saved once, after. */
  const draftUploadChainRef = useRef(new Map<string, Promise<void>>())
  const [draftUploads] = useState(createDraftUploads)
  const lastSavedDraftRef = useRef(new Map<string, SavedDraft>())
  /** Changes when a chat's saves begin anew after a break. */
  const draftSaveRunRef = useRef(new Map<string, symbol>())
  const draftBreakRef = useRef<ReturnType<typeof useDraftAfterBreak>>(null)
  /** What the session holds unsent, as it last confirmed it. */
  const confirmedDraft = useCallback((id: string): DraftContent => {
    const saved = lastSavedDraftRef.current.get(id)
    const chat = conversationsRef.current.find((c) => c.id === id)
    return {
      text: saved?.text ?? chat?.draftText ?? '',
      files:
        saved?.attachmentIds ??
        loadedDraftFilesRef.current.get(id) ??
        draftAttachmentIds(chat?.draftAttachments ?? []),
    }
  }, [])
  /** The session refused files of the draft: see where it is set. */
  const storeAgainRef = useRef((_id: string, _attachmentIds: string[]) => {})
  /** Chips stored again, until a save with them got through: refused once
      more, they would go on for ever. */
  const storedAgainRef = useRef(new Set<string>())
  /** Saves that failed, until one gets through: what the session may lack. */
  const unsavedDraftsRef = useRef(new Map<string, PendingDraft>())
  /** Saves sent since, not confirmed: the session may hold any of them. */
  const sentDraftsRef = useRef(new Map<string, SavedDraft[]>())
  /** The session's draft as the page read it, before the first change here. */
  const noteReadDraft = useCallback((id: string) => {
    const conv = conversationsRef.current.find((c) => c.id === id)
    const touched =
      draftTextsRef.current.has(id) ||
      draftAttachmentsRef.current.get(id) !== undefined
    // Before there is a session, nothing is saved in one.
    if (!conv || conv.draft || touched) return
    lastSavedDraftRef.current.set(id, {
      text: conv.draftText ?? '',
      attachmentIds: draftAttachmentIds(conv.draftAttachments ?? []),
    })
  }, [])
  /** The stored files a session came with, before this tab changed its list. */
  const loadedDraftFilesRef = useRef(new Map<string, string[]>())
  const pendingDraftRef = useRef<PendingDraft | null>(null)
  const draftTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  /** Per-session tail of the in-flight `session::set-draft` writes: saves
      chain so an older save can never land after (and clobber) a newer one
      — the case that matters is the post-send CLEAR racing a stale save. */
  const draftSaveChainRef = useRef(new Map<string, Promise<void>>())
  const replacedCopiesRef = useRef(createReplacedCopies())

  const patchConversation = useCallback(
    (id: string, patch: (c: Conversation) => Conversation) => {
      setConversations((list) => list.map((c) => (c.id === id ? patch(c) : c)))
    },
    [],
  )

  const serverEnabledRef = useRef(serverEnabled)
  serverEnabledRef.current = serverEnabled
  /** Save what the store has for a chat now; set further down. */
  const saveDraftNowRef = useRef((_id: string) => {})
  /** The chats a person wrote in here. What is unsent in any other is only a
      copy of what the session held when it was read. */
  const writtenHereRef = useRef(new Set<string>())
  /** Drafts that stayed after a break, until somebody writes on here. */
  const keptDraftsRef = useRef(new Map<string, KeptDraft>())
  const noteWritten = useCallback((id: string) => {
    keptDraftsRef.current.delete(id)
    const isEmpty =
      !draftTextsRef.current.get(id)?.trim() &&
      !draftAttachmentsRef.current.get(id)?.length
    if (isEmpty) writtenHereRef.current.delete(id)
    else writtenHereRef.current.add(id)
  }, [])
  // One sync ledger per store, including its page id and initial read time.
  const [draftSync] = useState(() =>
    createDraftSync({
      shared: () => serverEnabledRef.current === true,
      held: (id) => draftBreakRef.current?.holds(id) ?? false,
      kept: (id) => keptDraftsRef.current.get(id),
      letKeptGo: (id) => void keptDraftsRef.current.delete(id),
      conversation: (id) => conversationsRef.current.find((c) => c.id === id),
      patch: patchConversation,
      texts: draftTextsRef.current,
      attachments: draftAttachmentsRef.current,
      lastSaved: lastSavedDraftRef.current,
      sent: sentDraftsRef.current,
      failed: unsavedDraftsRef.current,
      onlyRead: (id) => void writtenHereRef.current.delete(id),
      tookWords: noteWritten,
      cancel: (id) => {
        if (pendingDraftRef.current?.id === id) pendingDraftRef.current = null
      },
      save: (id) => saveDraftNowRef.current(id),
    }),
  )

  // A metadata event does not say whether the session's updated_at moved
  // (touch: false keeps it), so the time is read back, once per burst:
  // bring_existing writes one event per conversation.
  const updatedAtReadTimersRef = useRef(
    new Map<string, ReturnType<typeof setTimeout>>(),
  )
  /** What is in the composer here (nothing, after a send) hasn't reached the
      session yet. */
  const savesDraft = useCallback((id: string): boolean => {
    if (
      pendingDraftRef.current?.id === id ||
      sentDraftsRef.current.has(id) ||
      draftSaveChainRef.current.has(id) ||
      draftUploadChainRef.current.has(id)
    )
      return true
    if (keptDraftsRef.current.has(id)) return false
    const saved = lastSavedDraftRef.current.get(id)
    const files = draftAttachmentsRef.current.get(id)
    if (files) {
      if (hasUnstoredDraftAttachments(files)) return true
      const known = saved?.attachmentIds ?? loadedDraftFilesRef.current.get(id)
      if (known && !sameIds(draftAttachmentIds(files), known)) return true
    }
    const typed = draftTextsRef.current.get(id)
    if (typed === undefined) return false
    const loaded = conversationsRef.current.find((c) => c.id === id)?.draftText
    return typed !== (saved?.text ?? loaded ?? '')
  }, [])
  /** Set where newer drafts are looked for, below. */
  const catchUpRef = useRef<ReturnType<typeof useDraftCatchUp>>(null)
  /**
   * An open composer in which nobody wrote shows what the session held when it
   * was read. Once that was sent from another browser it is emptied, or it
   * could go out twice. What was written here stays, and what nobody sent.
   */
  const emptySentBox = useCallback(
    async (id: string, meta: SessionMeta, looksAgain = true) => {
      const shown = (): DraftContent => {
        const chat = conversationsRef.current.find((c) => c.id === id)
        const first = catchUpRef.current?.shown(id)
        const files = draftAttachmentsRef.current.get(id)
        return {
          text:
            draftTextsRef.current.get(id) ??
            first?.text ??
            chat?.draftText ??
            '',
          files: files
            ? draftAttachmentIds(files)
            : (first?.files ??
              draftAttachmentIds(chat?.draftAttachments ?? [])),
        }
      }
      const isOurs = () =>
        writtenHereRef.current.has(id) ||
        savesDraft(id) ||
        !watchCountsRef.current.has(id)
      const here = shown()
      if (isOurs() || (!here.text.trim() && here.files.length === 0)) return
      if (meta.draft?.trim() || meta.draft_attachments?.length) return
      const tail = await fetchTranscriptTail(id, { limit: SENT_READ_LIMIT })
      const now = shown()
      if (isOurs() || now.text !== here.text || !sameIds(now.files, here.files))
        return
      if (!wasSent(here, tail.items)) {
        // The message may still be on its way into the chat.
        if (looksAgain)
          setTimeout(() => {
            getSession(id)
              .then((later) => later && emptySentBox(id, later, false))
              .catch(() => undefined)
          }, SENT_LOOK_AGAIN_MS)
        return
      }
      // At once: a key pressed in the old composer would save its words again.
      flushSync(() => {
        draftSync.takeDraft(id, meta)
        // With files alone the words are the same: it is filled again all the same.
        if (!here.text.trim()) refillComposers(id)
      })
      keptDraftsRef.current.delete(id)
      catchUpRef.current?.emptied(id)
    },
    [savesDraft, draftSync],
  )
  /**
   * Take over what the session holds unsent. A copy goes with it: over there
   * it was sent, replaced or deleted. What was written in this tab stays until
   * it is in another draft there or in a sent message. It is never saved again
   * from here: the message can still be on its way, and what was sent would
   * come back. Of an open composer: see `emptySentBox`.
   */
  const followServerDraft = useCallback(
    async (id: string, meta: SessionMeta) => {
      const chat = conversationsRef.current.find((c) => c.id === id)
      if (!chat || chat.draft) return
      if (watchCountsRef.current.has(id)) return emptySentBox(id, meta)
      const here: DraftContent = {
        text: draftTextsRef.current.get(id) ?? chat.draftText ?? '',
        files: draftAttachmentIds(
          draftAttachmentsRef.current.get(id) ?? chat.draftAttachments ?? [],
        ),
      }
      const there: DraftContent = {
        text: meta.draft ?? '',
        files: (meta.draft_attachments ?? []).map((a) => a.attachment_id),
      }
      const isKept = keptDraftsRef.current.has(id)
      if (isKept && !there.text.trim() && there.files.length === 0) return
      if (writtenHereRef.current.has(id)) {
        // Still as it was saved from here.
        if (here.text === there.text && sameIds(here.files, there.files)) return
        if (!isDraftIn(here, there)) {
          if (isKept) return
          const tail = await fetchTranscriptTail(id, { limit: SENT_READ_LIMIT })
          const sent = sentMessages(tail.items)
          // Written on here meanwhile, or not sent yet: it stays.
          if (savesDraft(id) || !isDraftIn(here, there, ...sent)) return
        }
      }
      if (watchCountsRef.current.has(id)) return
      draftTextsRef.current.delete(id)
      draftAttachmentsRef.current.delete(id)
      loadedDraftFilesRef.current.delete(id)
      lastSavedDraftRef.current.delete(id)
      writtenHereRef.current.delete(id)
      keptDraftsRef.current.delete(id)
      publishLiveDraft(id, undefined)
      patchConversation(id, (c) => withServerDraft(c, meta))
    },
    [patchConversation, savesDraft, emptySentBox],
  )
  const readUpdatedAt = useCallback(
    (sessionId: string, after = UPDATED_AT_READ_DELAY_MS) => {
      const timers = updatedAtReadTimersRef.current
      const key = `${after}:${sessionId}`
      const pending = timers.get(key)
      if (pending) clearTimeout(pending)
      timers.set(
        key,
        setTimeout(() => {
          timers.delete(key)
          const saved = !savesDraft(sessionId)
          void getSession(sessionId).then(
            (meta) => {
              if (!meta) return
              patchConversation(sessionId, (conversation) =>
                withServerUpdatedAt(conversation, meta),
              )
              // A read that left before a save landed knows the older draft.
              if (saved && !savesDraft(sessionId))
                followServerDraft(sessionId, meta).catch(() => undefined)
            },
            // The next list read or event brings the time; nothing to show.
            () => undefined,
          )
        }, after),
      )
    },
    [patchConversation, savesDraft, followServerDraft],
  )
  useEffect(() => {
    const timers = updatedAtReadTimersRef.current
    return () => {
      for (const timer of timers.values()) clearTimeout(timer)
      timers.clear()
    }
  }, [])

  const markConversationMissing = useCallback((id: string) => {
    setMissingSessionIds((current) =>
      current.includes(id) ? current : [...current, id],
    )
  }, [])

  const clearConversationMissing = useCallback((id: string) => {
    setMissingSessionIds((current) =>
      current.includes(id)
        ? current.filter((sessionId) => sessionId !== id)
        : current,
    )
  }, [])

  const invalidateSessionMetaLookup = useCallback((sessionId: string) => {
    const generations = sessionMetaLookupGenerationRef.current
    generations.set(sessionId, (generations.get(sessionId) ?? 0) + 1)
    const timer = sessionMetaLookupTimersRef.current.get(sessionId)
    if (timer) clearTimeout(timer)
    sessionMetaLookupTimersRef.current.delete(sessionId)
  }, [])

  /** Retire exact reads before a new connection/directory snapshot can win. */
  const invalidateSessionMetaLookups = useCallback(() => {
    for (const id of sessionMetaLookupGenerationRef.current.keys()) {
      invalidateSessionMetaLookup(id)
    }
  }, [invalidateSessionMetaLookup])

  const retryConversations = useCallback(() => {
    // Who asks for it gets everything read anew.
    changesCursorRef.current = null
    invalidateSessionMetaLookups()
    setRefreshRevision((revision) => revision + 1)
  }, [invalidateSessionMetaLookups])

  /** Begins a read of sessions the list does not hold; what it hands back
   * adds them, less the ones deleted meanwhile. */
  const beginSessionRead = useCallback(() => {
    const began = archiveReadBegins(archiveRef.current)
    const place = places.beginRead()
    const deletesBefore = deletesRef.current.count
    return (metas: readonly SessionMeta[]) => {
      const present = metas.filter(
        (meta) =>
          !missingSessionLookupGenerationRef.current.has(meta.session_id) &&
          (deletesRef.current.at.get(meta.session_id) ?? 0) <= deletesBefore,
      )
      const archive = archiveRef.current
      // As on the first page: what is listed is archived no more.
      reconcileListedArchives(archive, present, began)
      for (const meta of present)
        rememberParentLink(archive, meta.session_id, meta.metadata, began)
      setArchiveVersion(archive.version)
      place(present)
      setConversations((prev) => mergeSessionListSnapshot(prev, present))
    }
  }, [places])
  const readOlderSessions = useCallback(async () => {
    const add = beginSessionRead()
    const metas = await listOlderSessions()
    return () => add(metas)
  }, [beginSessionRead])
  const readSingleSession = useCallback(
    async (id: string) => {
      const began = archiveReadBegins(archiveRef.current)
      const add = beginSessionRead()
      const meta = await getSession(id)
      if (!meta || !hasRowOfItsOwn(meta)) return () => {}
      // A kept side chat goes when the conversation it came from is archived.
      // Not knowing counts as a failed read, or an archived one could show.
      const unread: unknown[] = []
      await readArchivedAncestry(
        archiveRef.current,
        meta,
        new Set(),
        (parentId) =>
          getSession(parentId).catch((err) => {
            unread.push(err)
            return null
          }),
        began,
      )
      if (unread.length > 0) throw unread[0]
      return () => add([meta])
    },
    [beginSessionRead],
  )
  const {
    older: olderConversations,
    restart: restartOlderConversations,
    readAgain: readUnreadConversations,
    forget: forgetOlderConversation,
  } = useOlderConversations(readOlderSessions, readSingleSession)
  // One that a page or an event brought after all is not missed any more, also
  // when it is hidden later.
  const unreadConversations = olderConversations.unread
  useEffect(() => {
    for (const id of unreadConversations)
      if (conversations.some((conversation) => conversation.id === id))
        forgetOlderConversation(id)
  }, [unreadConversations, conversations, forgetOlderConversation])

  /** chat-archive §7: an unarchived conversation's tree. Its records never
   * left (the sidebar only hid them), so the sessions it showed come back by
   * id. The ones this client never held come with the list, which starts over
   * from its top: the pages read before left them out. Once more after a
   * failure while the root stays active. */
  const restoreArchivedTree = useCallback(
    /** Resolves to whether nothing of the tree is missing any more. */
    (rootId: string): Promise<boolean> => {
      const attempt = async (retries: number): Promise<boolean> => {
        const add = beginSessionRead()
        try {
          const metas = await listSessions()
          restartOlderConversations()
          add(metas)
          return true
        } catch {
          if (archiveRef.current.roots.has(rootId)) return true
          if (retries === 0) return false
          await new Promise((resolve) => setTimeout(resolve, 1_000))
          return attempt(retries - 1)
        }
      }
      return attempt(1)
    },
    [beginSessionRead, restartOlderConversations],
  )

  const lookupSessionMeta = useCallback(
    (
      sessionId: string,
      options: {
        requireWatched?: boolean
        retries?: number
        /** The session as it was just read: applied without reading it. */
        meta?: SessionMeta
        /** Reads a session above it; `getSession` unless given. */
        readParent?: typeof getSession
        /** When `meta` was asked for: archive news since then counts more. */
        began?: number
        /** The same for where it stands in the list: snoozed, settled, pinned. */
        place?: ReturnType<typeof places.beginRead>
        /** It was taken in, with the tree of one that was unarchived, or is
         *  gone. Not called when a read failed, or when the session was
         *  created, deleted or looked up again first. */
        onSettled?: () => void
      } = {},
    ) => {
      invalidateSessionMetaLookup(sessionId)
      const generation =
        sessionMetaLookupGenerationRef.current.get(sessionId) ?? 0
      const directoryRefreshGeneration = directoryRefreshGenerationRef.current
      const retries = options.retries ?? 0

      const run = (attempt: number) => {
        sessionMetaLookupTimersRef.current.delete(sessionId)
        const given = attempt === 0 ? options.meta : undefined
        const began =
          (given && options.began) ?? archiveReadBegins(archiveRef.current)
        const place = (given && options.place) ?? places.beginRead()
        const read = given ? Promise.resolve(given) : getSession(sessionId)
        void read
          .then(async (meta) => {
            if (
              sessionMetaLookupGenerationRef.current.get(sessionId) !==
              generation
            ) {
              return
            }
            // A child whose parent is not listed may belong to a conversation
            // archived before this client knew it: read up its chain first.
            let isAncestryKnown: boolean | undefined
            if (
              meta &&
              !inArchivedTree(archiveRef.current, sessionId, meta.metadata)
            ) {
              isAncestryKnown = await readArchivedAncestry(
                archiveRef.current,
                meta,
                new Set(
                  visibleConversations(
                    conversationsRef.current,
                    archiveRef.current,
                  )
                    .filter(
                      ({ id, draft }) =>
                        !draft && !unsureAncestryRef.current.has(id),
                    )
                    .map((conversation) => conversation.id),
                ),
                options.readParent ?? getSession,
                began,
              )
              if (
                sessionMetaLookupGenerationRef.current.get(sessionId) !==
                generation
              ) {
                return
              }
            }
            if (
              options.requireWatched &&
              (watchCountsRef.current.get(sessionId) ?? 0) === 0
            ) {
              return
            }
            if (isAncestryKnown) unsureAncestryRef.current.delete(sessionId)
            else if (isAncestryKnown === false)
              unsureAncestryRef.current.add(sessionId)
            setConversationLoadErrors((current) => {
              if (current[sessionId] !== 'Unable to load this conversation.')
                return current
              const next = { ...current }
              delete next[sessionId]
              return next
            })
            // chat-archive §7: a read of a root says whether it is archived
            // (unless news came during the read). The record is kept either
            // way, for a panel that shows it; the sidebar leaves out the
            // sessions of an archived conversation.
            const archive = archiveRef.current
            if (meta) place([meta])
            else places.forget(sessionId)
            let tree: Promise<boolean> | undefined
            if (meta) {
              rememberParentLink(archive, sessionId, meta.metadata, began)
              const archived = isArchivedMetadata(meta.metadata)
              if (
                parentSessionIdOf(meta.metadata) === undefined &&
                applyArchiveRead(archive, sessionId, archived, began) &&
                !archived
              )
                tree = restoreArchivedTree(sessionId)
            } else {
              forgetArchiveSession(archive, sessionId)
            }
            setArchiveVersion(archive.version)
            const hidden =
              !!meta &&
              heldSessionInArchivedTree(
                archive,
                conversationsRef.current,
                sessionId,
                meta.metadata,
              )
            if (meta) {
              missingSessionLookupGenerationRef.current.delete(sessionId)
              clearConversationMissing(sessionId)
            } else {
              missingSessionLookupGenerationRef.current.set(sessionId, {
                lookupGeneration: generation,
                directoryRefreshGeneration,
              })
              markConversationMissing(sessionId)
            }
            const pending = pendingCompletionBellRef.current.get(sessionId)
            if (!meta || hidden) {
              pendingCompletionBellRef.current.delete(sessionId)
            } else if (pending) {
              pendingCompletionBellRef.current.delete(sessionId)
              if (shouldReplayQueuedCompletion(pending, meta)) {
                const existing = conversationsRef.current.find(
                  (conversation) => conversation.id === sessionId,
                )
                const merged = existing
                  ? mergeConversationMeta(existing, meta)
                  : conversationFromMeta(meta)
                if (!sleepsThroughRef.current(pending.event))
                  void ringForCompletionEvent(
                    pending.event,
                    conversationBeforeQueuedCompletion(merged, pending),
                  )
              }
            }
            setConversations((current) => {
              const existing = current.find(
                (conversation) => conversation.id === sessionId,
              )
              if (!meta) {
                return existing && !existing.draft
                  ? current.filter(
                      (conversation) => conversation.id !== sessionId,
                    )
                  : current
              }
              const merged = existing
                ? mergeConversationMeta(existing, meta)
                : conversationFromMeta(meta)
              if (!existing) return [merged, ...current]
              return current.map((conversation) =>
                conversation.id === sessionId ? merged : conversation,
              )
            })
            // Else the next break asks from before this change again.
            if (isAncestryKnown === false) return
            if (!tree) options.onSettled?.()
            else
              void tree.then((complete) => {
                if (complete) options.onSettled?.()
              })
          })
          .catch((err) => {
            const stillCurrent =
              sessionMetaLookupGenerationRef.current.get(sessionId) ===
              generation
            const stillWatched =
              !options.requireWatched ||
              (watchCountsRef.current.get(sessionId) ?? 0) > 0
            if (!stillCurrent || !stillWatched) return
            setConversationLoadErrors((current) => ({
              ...current,
              [sessionId]: 'Unable to load this conversation.',
            }))
            // No session-manager registered: a timer will not bring it back,
            // the workers-changed observer re-enables the store when it
            // arrives. Retrying here only writes an engine error line every
            // 5 s for as long as the panel stays open.
            if (isFunctionNotFound(err)) return
            const retryDelay =
              attempt < retries
                ? 500 * (attempt + 1)
                : options.requireWatched
                  ? 5_000
                  : null
            if (retryDelay === null) return
            // A mounted deep-link panel remains the owner of this retry. Keep
            // trying at a quiet cadence after the short initial backoff; an
            // unwatch or any newer directory event invalidates the generation.
            const timer = setTimeout(() => run(attempt + 1), retryDelay)
            sessionMetaLookupTimersRef.current.set(sessionId, timer)
          })
      }

      run(0)
    },
    [
      clearConversationMissing,
      invalidateSessionMetaLookup,
      markConversationMissing,
      places,
      restoreArchivedTree,
    ],
  )

  /* ── Boot + reconnect: refresh durable session metadata ───────────────── */
  useEffect(() => {
    invalidateSessionMetaLookups()
    if (!serverEnabled) {
      setConversationsLoading(false)
      setConversationsError(null)
      setConnectionState('connected')
      return
    }
    // A manual retry reuses the same connection and refreshes durable data.
    void refreshRevision
    setConversationsLoading(true)
    setConversationsError(null)
    let cancelled = false
    let off: (() => void) | undefined
    const subscription = getIiiClient().then((client) => {
      if (cancelled) return
      off = client.addConnectionStateListener((state) => {
        if (cancelled) return
        setConnectionState(state)
        invalidateSessionMetaLookups()
        if (state !== 'connected') {
          // Invalidate reads from the old socket, even before reconnect.
          directoryRefreshGenerationRef.current += 1
          setConversations(withoutStatusSince)
          renamesMissedRef.current = hadConnectionRef.current
          return
        }
        hadConnectionRef.current = true
        setConversationsLoading(true)
        setConversationsError(null)
        // Read the directory before issuing exact lookups. This gives the two
        // RPCs an unambiguous causal order: a later exact null may remove a
        // listed row, while a row created between the calls is seen by the
        // exact read instead of being hidden by a parallel negative result.
        const refreshGeneration = ++directoryRefreshGenerationRef.current
        for (const [
          sessionId,
          tombstone,
        ] of missingSessionLookupGenerationRef.current) {
          if (tombstone.directoryRefreshGeneration < refreshGeneration) {
            missingSessionLookupGenerationRef.current.delete(sessionId)
          }
        }
        const exactIds = [
          ...new Set([
            ...visibleSessionIdsRef.current,
            ...conversationsRef.current
              .filter(
                (conversation) =>
                  Boolean(conversation.parentId) &&
                  !conversation.draft &&
                  (conversation.status === 'idle' ||
                    conversation.status === 'working'),
              )
              .map((conversation) => conversation.id),
          ]),
        ]
        // What is read from here on is newer than any event of the lost
        // connection. By its date alone a move to a project would look older:
        // it leaves the session's `updated_at` as it is (`touch: false`).
        setConversations((current) =>
          current.map((conversation) =>
            conversation.draft ||
            (conversation.serverMetadataUpdatedAt === undefined &&
              conversation.serverStatusUpdatedAt === undefined)
              ? conversation
              : {
                  ...conversation,
                  serverMetadataUpdatedAt: undefined,
                  serverStatusUpdatedAt: undefined,
                },
          ),
        )
        const readTranscriptsAgain = (ids: readonly string[]) => {
          if (ids.length === 0) return
          const again = new Set(ids)
          // A request issued before the connection break cannot be trusted to
          // represent the post-reconnect transcript. Cancel it explicitly;
          // the epoch below starts a fresh durable read even when the session
          // was already marked unhydrated.
          cancelHydrationRunsForSessions(
            ids,
            hydrationRunsRef.current,
            hydrationBuffersRef.current,
          )
          for (const sessionId of ids) {
            const retryTimer = hydrationRetryTimersRef.current.get(sessionId)
            if (retryTimer) clearTimeout(retryTimer)
            hydrationRetryTimersRef.current.delete(sessionId)
          }
          hydrationEpochRef.current += 1
          // The others were asked for on this connection, and still count.
          for (const run of hydrationRunsRef.current.values())
            run.connectionEpoch = hydrationEpochRef.current
          setHydrationEpoch(hydrationEpochRef.current)
          setConversations((current) =>
            current.map((conversation) =>
              again.has(conversation.id) &&
              !conversation.draft &&
              conversation.hydrated
                ? { ...conversation, hydrated: false }
                : conversation,
            ),
          )
        }
        const since = changesCursorRef.current
        // Transcripts already read wait for word on whether they changed.
        const read = new Set(
          since === null
            ? []
            : conversationsRef.current
                .filter((conversation) => conversation.hydrated)
                .map((conversation) => conversation.id),
        )
        readTranscriptsAgain(exactIds.filter((id) => !read.has(id)))
        /** The cursor counts once all it stands for was taken in. */
        const askedAt = Date.now()
        const settleAll = (
          count: number,
          cursor: string | null,
          isListNew = true,
        ) => {
          let left = count
          const settled = () => {
            if (directoryRefreshGenerationRef.current !== refreshGeneration)
              return
            left -= 1
            if (left > 0) return
            changesCursorRef.current = cursor
            changesAskedAtRef.current = askedAt
            // Else the drafts it holds are still those from before.
            if (isListNew) draftBreakRef.current?.listed()
          }
          if (count === 0) settled()
          return settled
        }
        const readOwed = () => {
          const owed = owedReadsRef.current
          const batch = nextRevalidationBatch(
            [...owed].sort(),
            revalidatedAfterRef.current,
          )
          revalidatedAfterRef.current = batch.after
          for (const id of batch.ids)
            lookupSessionMeta(id, {
              retries: 1,
              onSettled: () => owed.delete(id),
            })
        }
        // Session events are at-least-once but not replayed. Ask what changed
        // while offline, or re-list when the engine can't tell, so terminal
        // child states missed meanwhile replace the cached working rows
        // instead of leaving false-active chips behind.
        void (async () => {
          let cursor: string | null = null
          let listed = true
          try {
            const asked = archiveReadBegins(archiveRef.current)
            const askedPlace = places.beginRead()
            // Whatever is younger is in the answer with its whole tree. The
            // engine's clock may be ahead of this one: its newest time counts.
            const before = conversationsRef.current.reduce(
              (newest, { draft, updatedAt }) =>
                draft ? newest : Math.max(newest, updatedAt),
              changesAskedAtRef.current,
            )
            const away =
              since === null
                ? null
                : await sessionChanges(since).catch(() => null)
            if (
              cancelled ||
              directoryRefreshGenerationRef.current !== refreshGeneration
            ) {
              return
            }
            const held = conversationsRef.current.filter(
              (conversation) => !conversation.draft,
            )
            const archive = archiveRef.current
            const heldIds = new Set([
              ...archive.roots,
              ...held.map((conversation) => conversation.id),
            ])
            // One deleted since the question was on its way stays deleted.
            const named = (away?.sessions ?? []).filter(
              (meta) =>
                !missingSessionLookupGenerationRef.current.has(meta.session_id),
            )
            if (away && !bringsBackATree(named, heldIds, before)) {
              const known = new Set([...exactIds, ...heldIds])
              setConversationsLoading(false)
              const changed = new Set(away.deleted)
              for (const meta of away.sessions) changed.add(meta.session_id)
              readTranscriptsAgain(
                exactIds.filter((id) => read.has(id) && changed.has(id)),
              )
              readUnreadConversations()
              // Its own read went down with the connection, and an unchanged
              // chat is not in the answer.
              for (const id of watchCountsRef.current.keys())
                if (
                  !changed.has(id) &&
                  !conversationsRef.current.some(
                    (conversation) => conversation.id === id,
                  )
                )
                  lookupSessionMeta(id, { requireWatched: true, retries: 2 })
              const { take, read: missing } = changedRowsToTake(named, {
                known,
                listed: onListedPages,
              })
              const alone = [
                ...missing,
                ...away.deleted.filter((id) => known.has(id)),
              ]
              const onSettled = settleAll(
                take.length + alone.length,
                away.cursor,
              )
              // Many sub-agents of one chat ask for the same parent.
              const parents = new Map(
                away.sessions.map((meta) => [
                  meta.session_id,
                  Promise.resolve<SessionMeta | null>(meta),
                ]),
              )
              const readParent = (id: string) => {
                const parent = parents.get(id) ?? getSession(id)
                parents.set(id, parent)
                return parent
              }
              for (const meta of take)
                lookupSessionMeta(meta.session_id, {
                  meta,
                  began: asked,
                  place: askedPlace,
                  readParent,
                  onSettled,
                })
              for (const id of alone)
                lookupSessionMeta(id, { retries: 2, onSettled })
              for (const id of changed) owedReadsRef.current.delete(id)
              // What is snoozed or settled can stand outside of the list.
              if (changed.size > 0) setListReads((reads) => reads + 1)
              readOwed()
              return
            }
            changesCursorRef.current = null
            readTranscriptsAgain(exactIds.filter((id) => read.has(id)))
            const began = archiveReadBegins(archiveRef.current)
            const place = places.beginRead()
            const metas = await listSessions((next) => {
              cursor = next
            })
            if (
              cancelled ||
              directoryRefreshGenerationRef.current !== refreshGeneration
            ) {
              return
            }
            // Now that session-manager answers, names are read again: a
            // rename missed meanwhile is told to nobody twice.
            if (renamesMissedRef.current) {
              renamesMissedRef.current = false
              refreshMentionViews()
            }
            // A remembered archive the page contradicts was undone while
            // offline: the root and its tree come back.
            reconcileListedArchives(archiveRef.current, metas, began)
            // What the page leaves out may be archived, deleted, unarchived
            // or just past its end: a bounded batch of exact reads, a
            // different one each time (chat-archive §7).
            owedReadsRef.current = new Set(
              revalidationCandidates(
                conversationsRef.current,
                archiveRef.current,
                new Set(metas.map((meta) => meta.session_id)),
                new Set([...exactIds, ...archiveReadFromTopRef.current()]),
              ),
            )
            setConversationsLoading(false)
            setConversationsError(null)
            const safeMetas = metas.filter((meta) => {
              const currentGeneration =
                sessionMetaLookupGenerationRef.current.get(meta.session_id) ?? 0
              const tombstone = missingSessionLookupGenerationRef.current.get(
                meta.session_id,
              )
              return shouldAcceptReconnectDirectoryRow({
                currentGeneration,
                missingGeneration: missingGenerationForDirectoryRefresh(
                  tombstone,
                  refreshGeneration,
                ),
              })
            })
            if (safeMetas.length > 0) {
              const listedIds = new Set(
                safeMetas.map((meta) => meta.session_id),
              )
              setMissingSessionIds((current) =>
                current.some((id) => listedIds.has(id))
                  ? current.filter((id) => !listedIds.has(id))
                  : current,
              )
            }
            for (const meta of safeMetas)
              rememberParentLink(
                archiveRef.current,
                meta.session_id,
                meta.metadata,
                began,
              )
            setArchiveVersion(archiveRef.current.version)
            place(safeMetas)
            restartOlderConversations()
            setConversations((prev) =>
              mergeSessionListSnapshot(prev, safeMetas),
            )
            setListReads((reads) => reads + 1)
          } catch (err) {
            if (
              cancelled ||
              directoryRefreshGenerationRef.current !== refreshGeneration
            )
              return
            cursor = null
            listed = false
            setConversationsLoading(false)
            setConversationsError('Unable to load conversations.')
            if (import.meta.env.DEV) {
              console.warn('[conversations] session::list failed', err)
            }
          }
          if (
            cancelled ||
            directoryRefreshGenerationRef.current !== refreshGeneration
          ) {
            return
          }
          const onSettled = settleAll(exactIds.length, cursor, listed)
          for (const sessionId of exactIds) {
            const requireWatched =
              (watchCountsRef.current.get(sessionId) ?? 0) > 0
            lookupSessionMeta(sessionId, {
              requireWatched,
              retries: 2,
              onSettled,
            })
          }
          if (listed) readOwed()
        })()
      })
    })
    void subscription.catch(() => {
      if (cancelled) return
      setConnectionState('failed')
      setConversationsLoading(false)
      setConversationsError('Unable to load conversations.')
    })
    return () => {
      cancelled = true
      off?.()
    }
  }, [
    serverEnabled,
    lookupSessionMeta,
    refreshRevision,
    invalidateSessionMetaLookups,
    places,
    restartOlderConversations,
    readUnreadConversations,
  ])

  /* ── Sidebar-level live events (all sessions) ─────────────────────────── */
  useEffect(() => {
    if (!serverEnabled) return
    let cancelled = false
    let off: (() => void) | null = null
    // chat-archive §7: an unarchived root shows again with the records it
    // kept; one this client never held is read, and the sidebar's list
    // brings the rest of its tree.
    const showUnarchived = (rootId: string) => {
      if (!conversationsRef.current.some((c) => c.id === rootId))
        lookupSessionMeta(rootId, { retries: 1 })
      void restoreArchivedTree(rootId)
    }
    // An archive and an unarchive at the same time cannot be ordered: read
    // the root. News about it during the read (a newer event, another tie
    // with its own read, another read) wins over this one. A failed read
    // settles nothing: it is tried again (3 more times, backing off) while
    // no news has come.
    const settleArchiveTie = (rootId: string) => {
      const began = archiveReadBegins(archiveRef.current)
      const attempt = (retries: number) => {
        void getSession(rootId)
          .then((meta) => {
            if (cancelled || !meta) return
            const archive = archiveRef.current
            const archived = isArchivedMetadata(meta.metadata)
            if (!applyArchiveRead(archive, rootId, archived, began)) return
            setArchiveVersion(archive.version)
            if (!archived) showUnarchived(rootId)
          })
          .catch(() => {
            if (cancelled || retries === 0) return
            if ((archiveRef.current.newsAt.get(rootId) ?? 0) > began) return
            setTimeout(
              () => attempt(retries - 1),
              TIE_READ_RETRY_MS * 2 ** (TIE_READ_RETRIES - retries),
            )
          })
      }
      attempt(TIE_READ_RETRIES)
    }
    const subscription = getIiiClient().then((client) => {
      if (cancelled) return
      off = subscribeSessionDirectory(client, {
        onCreated: (event) => {
          // Deleted while the engine made it (`ensureSession` takes it back).
          if (deletedRef.current.has(event.session_id)) return
          clearConversationMissing(event.session_id)
          invalidateSessionMetaLookup(event.session_id)
          missingSessionLookupGenerationRef.current.delete(event.session_id)
          setConversations((prev) => {
            const existing = prev.find((c) => c.id === event.session_id)
            if (existing) {
              // The first send materialises the draft; flip it server-backed.
              return prev.map((conversation) => {
                if (
                  conversation.id !== event.session_id ||
                  !conversation.draft
                ) {
                  return conversation
                }
                return {
                  ...conversation,
                  draft: false,
                  serverTitled:
                    Boolean(event.title) || conversation.serverTitled,
                  serverMetaUpdatedAt: Math.max(
                    conversation.serverMetaUpdatedAt ?? -Infinity,
                    event.created_at,
                  ),
                  hierarchyResolved: true,
                  serverMetadataUpdatedAt: Math.max(
                    conversation.serverMetadataUpdatedAt ?? -Infinity,
                    event.created_at,
                  ),
                  serverStatusUpdatedAt: Math.max(
                    conversation.serverStatusUpdatedAt ?? -Infinity,
                    event.created_at,
                  ),
                }
              })
            }
            const stub: Conversation = {
              id: event.session_id,
              title: event.title || event.session_id,
              serverTitled: Boolean(event.title),
              model: null,
              messages: [],
              announced: true,
              status: event.status,
              serverMetaUpdatedAt: event.created_at,
              serverMetadataUpdatedAt: event.created_at,
              serverStatusUpdatedAt: event.created_at,
              hydrated: false,
              createdAt: event.created_at,
              updatedAt: event.created_at,
            }
            return [stub, ...prev]
          })
          // `session::on-created` carries no metadata (by contract), so a spawned
          // sub-agent / workflow node arrives here with no parent link and would
          // sit flat until a reload re-lists it. Fetch its meta once to learn
          // parent_session_id so it nests live in the sidebar tree.
          if (!cancelled) {
            const requireWatched =
              (watchCountsRef.current.get(event.session_id) ?? 0) > 0
            lookupSessionMeta(event.session_id, {
              requireWatched,
              retries: requireWatched ? 2 : 1,
            })
          }
        },
        onMetaUpdated: (event) => {
          mentionRenamed(
            'session',
            event.session_id,
            chatLabel(event.title),
            event.timestamp,
          )
          clearConversationMissing(event.session_id)
          missingSessionLookupGenerationRef.current.delete(event.session_id)
          if (!places.heard(event))
            lookupSessionMeta(event.session_id, { retries: 1 })
          const current = conversationsRef.current.find(
            (conversation) => conversation.id === event.session_id,
          )
          // Marked unread on another device, a chat from before `status_since`
          // has one now, which the event doesn't carry.
          if (
            current &&
            current.statusChangedAt === undefined &&
            (readAtIn(event.metadata) ?? current.updatedAt) < current.updatedAt
          )
            lookupSessionMeta(event.session_id, { retries: 1 })
          // chat-archive §7: a root's event says whether it is archived.
          // Delivery is unordered: an older event that would flip it is
          // ignored, and one at the same time with the other state is
          // settled by a read. The record takes the event either way (a
          // panel may show it); the sidebar follows the archive state.
          const archive = archiveRef.current
          const archived = isArchivedMetadata(event.metadata)
          let archiveChanged = false
          if (parentSessionIdOf(event.metadata) === undefined) {
            // An archive older than what the row already shows (a list read
            // after an Undo's unarchive) is stale too.
            if (
              archived &&
              !archive.roots.has(event.session_id) &&
              current?.serverMetadataUpdatedAt !== undefined &&
              event.timestamp < current.serverMetadataUpdatedAt
            )
              return
            const outcome = applyArchiveEvent(
              archive,
              event.session_id,
              archived,
              event.timestamp,
            )
            if (
              outcome === 'stale' &&
              archived !== archive.roots.has(event.session_id)
            )
              return
            if (outcome === 'tie') {
              settleArchiveTie(event.session_id)
              return
            }
            archiveChanged = outcome === 'changed'
            // An answer to an earlier click, while a later one is on its way.
            if (archiveOutweighsRef.current(event.session_id, archived)) {
              applyArchiveRead(
                archive,
                event.session_id,
                !archived,
                archiveReadBegins(archive),
              )
              archiveChanged = false
            }
          }
          // An event older than the newest applied to this session (a side
          // chat's link from before it was kept as a conversation of its
          // own) does not bring its link back.
          const newest = archive.lastEvent.get(event.session_id)
          if (newest === undefined || event.timestamp >= newest.at)
            rememberParentLink(archive, event.session_id, event.metadata)
          setArchiveVersion(archive.version)
          if (archiveChanged && !archived) showUnarchived(event.session_id)
          if (archived) forgetOlderConversation(event.session_id)
          // A session of an archived conversation this client does not hold
          // (a sub-agent, a side chat, the root): no record, no read. Only a
          // chat archived just now is read, since the archive shows it.
          if (
            !current &&
            heldSessionInArchivedTree(
              archive,
              conversationsRef.current,
              event.session_id,
              event.metadata,
            )
          ) {
            if (archiveChanged && archived && getChatCapabilities().archive)
              lookupSessionMeta(event.session_id, { retries: 1 })
            return
          }
          const known = current !== undefined
          const next = current && applyConversationMetadataEvent(current, event)
          const moved = current !== undefined && onlyMoved(current, event)
          // Like editMeta: an edit before the next render builds on this event.
          if (next)
            conversationsRef.current = conversationsRef.current.map((c) =>
              c === current ? next : c,
            )
          const patch = () =>
            patchConversation(event.session_id, (conversation) =>
              applyConversationMetadataEvent(conversation, event),
            )
          // A group is one event for each member: the list takes them together.
          if (moved) places.soon(patch)
          else patch()
          // A harness move re-roots the chat without going through
          // setWorkingDir: that would write the root back and make the
          // agent's worktree the folder for new chats.
          const movedTo = next?.workingDir
          if (movedTo && movedTo !== current?.workingDir)
            void releaseConsoleClaimIfAny(event.session_id, {
              keepPath: movedTo,
            })
          // The row's time is the session's updated_at, never this event's
          // (an archive, a snooze and a group keep it).
          if (known && !archiveChanged && !moved)
            readUpdatedAt(event.session_id)
          if (!known) {
            const requireWatched =
              (watchCountsRef.current.get(event.session_id) ?? 0) > 0
            lookupSessionMeta(event.session_id, {
              requireWatched,
              retries: requireWatched ? 2 : 1,
            })
          }
        },
        onStatusChanged: (event) => {
          // The first result brings the chat's first mark with it.
          if (
            !places.reads.heard(
              event.session_id,
              event.session_metadata,
              event.timestamp,
            )
          )
            lookupSessionMeta(event.session_id, { retries: 1 })
          clearConversationMissing(event.session_id)
          missingSessionLookupGenerationRef.current.delete(event.session_id)
          const conversation = conversationsRef.current.find(
            (candidate) => candidate.id === event.session_id,
          )
          const known = conversation !== undefined
          // A session of an archived conversation (a sub-agent finishing, a
          // stop landing after the archive): no row, no bell, no read; a
          // record this client holds (a panel may show it) takes the status
          // (chat-archive §7).
          if (
            heldSessionInArchivedTree(
              archiveRef.current,
              conversationsRef.current,
              event.session_id,
            )
          ) {
            pendingCompletionBellRef.current.delete(event.session_id)
            if (known)
              patchConversation(event.session_id, (current) =>
                applyConversationStatusEvent(current, event),
              )
            return
          }
          const pending = pendingCompletionBellAfterStatus(
            pendingCompletionBellRef.current.get(event.session_id),
            event,
            conversation,
          )
          if (pending) {
            pendingCompletionBellRef.current.set(event.session_id, pending)
          } else {
            pendingCompletionBellRef.current.delete(event.session_id)
            if (!sleepsThroughRef.current(event))
              void ringForCompletionEvent(event, conversation)
          }
          patchConversation(event.session_id, (current) =>
            applyConversationStatusEvent(current, event),
          )
          // A turn began in a chat with something unsent: another browser may
          // have sent just that, and saving a draft makes no event.
          if (
            event.status === 'working' &&
            (watchCountsRef.current.has(event.session_id) ||
              conversation?.draftText ||
              conversation?.draftAttachments ||
              draftTextsRef.current.get(event.session_id))
          )
            readUpdatedAt(event.session_id, SENT_DRAFT_READ_DELAY_MS)
          if (!known) {
            const requireWatched =
              (watchCountsRef.current.get(event.session_id) ?? 0) > 0
            lookupSessionMeta(event.session_id, {
              requireWatched,
              retries: requireWatched ? 2 : 1,
            })
          }
        },
        onDeleted: (event) => {
          // A deleted chat never comes back as the draft it started as.
          retireChatDraftSeed(event.session_id)
          tellMentionsOfDelete(conversationsRef.current, event.session_id)
          forgetSavedChats([event.session_id])
          releaseMessage(event.session_id)
          forgetPanelStates(event.session_id)
          letUnsentGoRef.current(event.session_id)
          dismissBackgroundNotice(event.session_id)
          forgetArchiveSession(archiveRef.current, event.session_id)
          places.forget(event.session_id)
          setArchiveVersion(archiveRef.current.version)
          deletesRef.current.count += 1
          deletesRef.current.at.set(event.session_id, deletesRef.current.count)
          forgetOlderConversation(event.session_id)
          markConversationMissing(event.session_id)
          invalidateSessionMetaLookup(event.session_id)
          pendingCompletionBellRef.current.delete(event.session_id)
          missingSessionLookupGenerationRef.current.set(event.session_id, {
            lookupGeneration:
              sessionMetaLookupGenerationRef.current.get(event.session_id) ?? 0,
            directoryRefreshGeneration: directoryRefreshGenerationRef.current,
          })
          cancelHydrationRunsForSessions(
            [event.session_id],
            hydrationRunsRef.current,
            hydrationBuffersRef.current,
          )
          transcriptSubscriptionsRef.current.get(event.session_id)?.()
          transcriptSubscriptionsRef.current.delete(event.session_id)
          transcriptSubscriptionEpochsRef.current.delete(event.session_id)
          const retryTimer = hydrationRetryTimersRef.current.get(
            event.session_id,
          )
          if (retryTimer) clearTimeout(retryTimer)
          hydrationRetryTimersRef.current.delete(event.session_id)
          setConversations((list) =>
            list.filter((c) => c.id !== event.session_id),
          )
          draftSync.forgetDraft(event.session_id)
          revisionsRef.current.delete(event.session_id)
          setActiveId((current) =>
            current === event.session_id ? null : current,
          )
        },
      })
    })
    void subscription.catch(() => {
      // The connection notice and directory read own bootstrap feedback.
    })
    return () => {
      cancelled = true
      off?.()
    }
  }, [
    serverEnabled,
    draftSync,
    clearConversationMissing,
    markConversationMissing,
    patchConversation,
    invalidateSessionMetaLookup,
    lookupSessionMeta,
    places,
    readUpdatedAt,
    restoreArchivedTree,
    forgetOlderConversation,
  ])

  /* ── Visible-session transcripts: live reconcile + hydration ──────────── */
  // Every mounted ChatPanel registers explicitly. Keeping the global active
  // id here would leave a transcript subscription alive after the final chat
  // panel closes.
  const watchedIds = useMemo(
    () => new Set(watchedSessionIds),
    [watchedSessionIds],
  )
  const watchedIdsSignature = JSON.stringify([...watchedIds].sort())
  const serverWatchedIds = useMemo(
    () =>
      conversations
        .filter(
          (conversation) =>
            watchedIds.has(conversation.id) && !conversation.draft,
        )
        .map((conversation) => conversation.id)
        .sort(),
    [conversations, watchedIds],
  )
  const serverWatchedSignature = JSON.stringify(serverWatchedIds)
  visibleSessionIdsRef.current = [...watchedIds].sort()

  useEffect(() => {
    // Retry and reconnect must reconcile missing bindings even when the
    // watched IDs and their already-hydrated conversations did not change.
    void refreshRevision
    void watchLifecycleRevision
    const subscriptions = transcriptSubscriptionsRef.current
    const failures = transcriptSubscriptionFailuresRef.current
    const wanted = new Set(
      serverEnabled ? sessionIdsFromSignature(serverWatchedSignature) : [],
    )
    for (const [sessionId, off] of subscriptions) {
      if (
        wanted.has(sessionId) &&
        transcriptSubscriptionEpochsRef.current.get(sessionId) ===
          (watchLifecycleEpochsRef.current.get(sessionId) ?? 0)
      ) {
        continue
      }
      off()
      subscriptions.delete(sessionId)
      transcriptSubscriptionEpochsRef.current.delete(sessionId)
    }
    for (const sessionId of failures) {
      if (!wanted.has(sessionId)) failures.delete(sessionId)
    }
    setTranscriptSubscriptionErrors((current) => {
      const removed = Object.keys(current).filter((id) => !wanted.has(id))
      if (removed.length === 0) return current
      const next = { ...current }
      for (const id of removed) delete next[id]
      return next
    })
    if (!serverEnabled || wanted.size === 0 || connectionState !== 'connected')
      return

    let cancelled = false
    const retryTimers = new Map<string, ReturnType<typeof setTimeout>>()
    const revisionsFor = (sessionId: string) => {
      let revisions = revisionsRef.current.get(sessionId)
      if (!revisions) {
        revisions = new Map()
        revisionsRef.current.set(sessionId, revisions)
      }
      return revisions
    }

    const readBack = (sessionId: string) => {
      // Cancel only this session's read; sibling panels stay untouched.
      cancelHydrationRunsForSessions(
        [sessionId],
        hydrationRunsRef.current,
        hydrationBuffersRef.current,
      )
      const timer = hydrationRetryTimersRef.current.get(sessionId)
      if (timer) clearTimeout(timer)
      hydrationRetryTimersRef.current.delete(sessionId)
      patchConversation(sessionId, (conversation) => ({
        ...conversation,
        hydrated: false,
      }))
      setWatchLifecycleRevision((revision) => revision + 1)
    }

    const subscription = getIiiClient().then((client) => {
      if (cancelled) return
      for (const sessionId of wanted) {
        if (subscriptions.has(sessionId)) continue
        const watchEpoch = watchLifecycleEpochsRef.current.get(sessionId) ?? 0
        // Live handlers survive this effect's reconciliation. Only the
        // watch lifecycle (not the effect's cancelled flag) invalidates them.
        const stillWatched = () =>
          (watchCountsRef.current.get(sessionId) ?? 0) > 0 &&
          (watchLifecycleEpochsRef.current.get(sessionId) ?? 0) === watchEpoch
        const parents = new Map<string, string>()
        const handlers = {
          onMissed: () => {
            if (stillWatched()) readBack(sessionId)
          },
          onMessageAdded: (event: MessageAddedEvent) => {
            if (!stillWatched()) return
            if (event.custom?.custom_type === WENT_BACK_CUSTOM_TYPE) {
              // Another way than the one held here, in whichever window it was
              // asked for. A read already on its way may still answer the old one.
              cancelHydrationRunsForSessions(
                [sessionId],
                hydrationRunsRef.current,
                hydrationBuffersRef.current,
              )
              const timer = hydrationRetryTimersRef.current.get(sessionId)
              if (timer) clearTimeout(timer)
              hydrationRetryTimersRef.current.delete(sessionId)
              patchConversation(sessionId, (conversation) => ({
                ...conversation,
                hydrated: false,
                wayChanged: true,
              }))
              hydrationEpochRef.current += 1
              setHydrationEpoch(hydrationEpochRef.current)
              return
            }
            if (event.parent_id) parents.set(event.entry_id, event.parent_id)
            const item = {
              entry_id: event.entry_id,
              parent_id: event.parent_id,
              message: event.message,
              custom: event.custom,
              origin: event.origin,
              elided: event.elided,
              brief: event.brief,
              revision: 0,
              from: event.from,
              sender: event.sender,
            }
            hydrationBuffersRef.current
              .get(sessionId)
              ?.push({ item, updated: false })
            patchConversation(sessionId, (conversation) =>
              markDurableStarted(
                {
                  ...conversation,
                  messages: inChainOrder(
                    applyEntryUpsert(conversation.messages, item, {
                      sessionId,
                      working: conversation.status === 'working',
                    }),
                    item.entry_id,
                    parents,
                  ),
                  updatedAt: event.timestamp,
                },
                item.message?.role === 'assistant',
              ),
            )
          },
          onMessageUpdated: (event: MessageUpdatedEvent) => {
            if (!stillWatched()) return
            const revisions = revisionsFor(sessionId)
            const previous = revisions.get(event.entry_id) ?? -1
            if (event.revision <= previous) return
            revisions.set(event.entry_id, event.revision)
            const item = {
              entry_id: event.entry_id,
              message: event.message,
              origin: event.origin,
              elided: event.elided,
              brief: event.brief,
              revision: event.revision,
            }
            hydrationBuffersRef.current
              .get(sessionId)
              ?.push({ item, updated: true })
            patchConversation(sessionId, (conversation) =>
              markDurableStarted(
                {
                  ...conversation,
                  messages: inChainOrder(
                    applyEntryUpsert(conversation.messages, item, {
                      sessionId,
                      streaming: conversation.status === 'working',
                      working: conversation.status === 'working',
                    }),
                    item.entry_id,
                    parents,
                  ),
                  updatedAt: event.timestamp,
                },
                item.message?.role === 'assistant',
              ),
            )
          },
        }
        const setup = () => {
          retryTimers.delete(sessionId)
          if (cancelled || !stillWatched() || subscriptions.has(sessionId))
            return
          let off: () => void
          try {
            off = subscribeSessionTranscript(
              client,
              sessionId,
              handlers,
              // One that a worker's page names later comes whole meanwhile.
              briefFunctions(),
            )
          } catch {
            if (cancelled || !stillWatched()) return
            failures.add(sessionId)
            setTranscriptSubscriptionErrors((current) => ({
              ...current,
              [sessionId]: 'Unable to receive live messages. Retrying…',
            }))
            retryTimers.set(sessionId, setTimeout(setup, 2_000))
            return
          }
          if (cancelled || !stillWatched()) {
            off()
            return
          }
          subscriptions.set(sessionId, off)
          transcriptSubscriptionEpochsRef.current.set(sessionId, watchEpoch)
          if (failures.delete(sessionId)) {
            setTranscriptSubscriptionErrors((current) => {
              const next = { ...current }
              delete next[sessionId]
              return next
            })
            // Subscribe first, then read back events missed during the gap.
            readBack(sessionId)
          }
        }
        setup()
      }
    })
    void subscription.catch(() => {
      // The connection notice and directory read own bootstrap feedback.
    })
    return () => {
      cancelled = true
      for (const timer of retryTimers.values()) clearTimeout(timer)
    }
  }, [
    serverEnabled,
    serverWatchedSignature,
    watchLifecycleRevision,
    refreshRevision,
    connectionState,
    patchConversation,
  ])

  const hydrationTargetIds = serverWatchedIds.filter((sessionId) =>
    conversations.some(
      (conversation) => conversation.id === sessionId && !conversation.hydrated,
    ),
  )
  const hydrationTargetSignature = JSON.stringify(hydrationTargetIds)
  useEffect(() => {
    // See the transcript subscription effect above.
    void watchLifecycleRevision
    void hydrationEpoch
    const runs = hydrationRunsRef.current
    const wanted = new Set(
      serverEnabled ? sessionIdsFromSignature(serverWatchedSignature) : [],
    )
    for (const [sessionId, run] of runs) {
      if (
        wanted.has(sessionId) &&
        run.watchEpoch === (watchLifecycleEpochsRef.current.get(sessionId) ?? 0)
      ) {
        continue
      }
      run.cancelled = true
      runs.delete(sessionId)
      hydrationBuffersRef.current.delete(sessionId)
    }
    if (!serverEnabled) return

    for (const sessionId of sessionIdsFromSignature(hydrationTargetSignature)) {
      if (runs.has(sessionId)) continue
      // One buffer per session lets sibling panels hydrate concurrently while
      // preserving live revisions that race either durable read.
      const upserts: HydrationUpsert[] = []
      const watchEpoch = watchLifecycleEpochsRef.current.get(sessionId) ?? 0
      const run: HydrationRun = {
        cancelled: false,
        // Not the state: this can run between its change and the next render.
        connectionEpoch: hydrationEpochRef.current,
        watchEpoch,
        upserts,
      }
      runs.set(sessionId, run)
      hydrationBuffersRef.current.set(sessionId, upserts)
      void fetchHydrationPage(sessionId)
        .then(({ items, page }) => {
          if (
            run.cancelled ||
            run.connectionEpoch !== hydrationEpochRef.current ||
            run.watchEpoch !==
              (watchLifecycleEpochsRef.current.get(sessionId) ?? 0)
          ) {
            return
          }
          clearConversationLoadError(sessionId)
          patchConversation(sessionId, (conversation) =>
            mergeHydratedConversation(conversation, items, upserts, page),
          )
          const retryTimer = hydrationRetryTimersRef.current.get(sessionId)
          if (retryTimer) clearTimeout(retryTimer)
          hydrationRetryTimersRef.current.delete(sessionId)
        })
        .catch((err) => {
          if (
            run.cancelled ||
            run.connectionEpoch !== hydrationEpochRef.current ||
            run.watchEpoch !==
              (watchLifecycleEpochsRef.current.get(sessionId) ?? 0)
          ) {
            return
          }
          setConversationLoadErrors((current) => ({
            ...current,
            [sessionId]:
              'Unable to load messages. Showing any messages already available.',
          }))
          patchConversation(sessionId, completeFailedHydration)
          // Same as the meta lookup: a missing session-manager is not a
          // transient read failure. Re-hydrating every 2 s against a
          // function nobody registered was ~30 engine error lines a minute
          // per watched conversation.
          if (
            (watchCountsRef.current.get(sessionId) ?? 0) > 0 &&
            !hydrationRetryTimersRef.current.has(sessionId) &&
            !isFunctionNotFound(err)
          ) {
            const retryTimer = setTimeout(() => {
              hydrationRetryTimersRef.current.delete(sessionId)
              if ((watchCountsRef.current.get(sessionId) ?? 0) === 0) return
              patchConversation(sessionId, (conversation) =>
                conversation.hydrated
                  ? { ...conversation, hydrated: false }
                  : conversation,
              )
            }, 2_000)
            hydrationRetryTimersRef.current.set(sessionId, retryTimer)
          }
          if (import.meta.env.DEV) {
            console.warn(
              '[conversations] transcript hydration failed',
              sessionId,
              err,
            )
          }
        })
        .finally(() => {
          if (runs.get(sessionId) === run) runs.delete(sessionId)
          if (hydrationBuffersRef.current.get(sessionId) === upserts) {
            hydrationBuffersRef.current.delete(sessionId)
          }
        })
    }
  }, [
    serverEnabled,
    serverWatchedSignature,
    hydrationTargetSignature,
    hydrationEpoch,
    watchLifecycleRevision,
    patchConversation,
    clearConversationLoadError,
  ])

  useEffect(
    () => () => {
      for (const off of transcriptSubscriptionsRef.current.values()) off()
      transcriptSubscriptionsRef.current.clear()
      transcriptSubscriptionEpochsRef.current.clear()
      watchLifecycleEpochsRef.current.clear()
      for (const run of hydrationRunsRef.current.values()) run.cancelled = true
      hydrationRunsRef.current.clear()
      hydrationBuffersRef.current.clear()
      for (const timer of hydrationRetryTimersRef.current.values()) {
        clearTimeout(timer)
      }
      hydrationRetryTimersRef.current.clear()
      for (const timer of sessionMetaLookupTimersRef.current.values()) {
        clearTimeout(timer)
      }
      sessionMetaLookupTimersRef.current.clear()
      for (const [
        sessionId,
        generation,
      ] of sessionMetaLookupGenerationRef.current) {
        sessionMetaLookupGenerationRef.current.set(sessionId, generation + 1)
      }
      missingSessionLookupGenerationRef.current.clear()
      pendingCompletionBellRef.current.clear()
    },
    [],
  )

  /* Sessions without a mounted panel receive no transcript events. Mark them
     stale when visibility changes so reopening always re-reads durable truth. */
  useEffect(() => {
    if (!serverEnabled) return
    setConversations((previous) =>
      markUnwatchedStale(
        previous,
        new Set(sessionIdsFromSignature(watchedIdsSignature)),
      ),
    )
  }, [serverEnabled, watchedIdsSignature])

  /* Migrate model ids once catalog-backed keys are known (local-only; the
     server metadata is rewritten on the next explicit model change). Gated
     on catalogReady so a stale placeholder catalog can't clobber picks. */
  useEffect(() => {
    if (!catalogSig) return
    if (catalogReady === false) return
    const keys = catalogSig.split('\u0001')
    const valid = new Set(keys)
    // A provider's declared default first, then the router's first model.
    const preferred =
      preferredModel && valid.has(preferredModel) ? preferredModel : null
    const fallback =
      preferred ??
      (firstCatalogKey && valid.has(firstCatalogKey)
        ? firstCatalogKey
        : keys[0])
    // The provider list can land after the catalog; remember the interim
    // pick so drafts still on it follow the provider default when it arrives.
    const interim = interimModelRef.current
    interimModelRef.current = preferred ? null : fallback
    // Only a stored pick, not the favorite that stands in before there is one.
    const last = loadLastModel(EMPTY_MODEL_SET)
    const start = loadLastModel(valid)
    const draftModel = start && valid.has(start) ? start : fallback
    // Before any chat was started that is a favorite, which has an effort.
    const draftLevel =
      last === null
        ? (loadLastThinkingLevel(valid) ?? DEFAULT_THINKING_LEVEL)
        : null
    for (const key of keys) offeredModelsRef.current.add(key)
    // Only the person's own pick waits out its provider's restart (picking
    // saves it as the last model); a draft the page seated on a fallback
    // follows the catalog back to that pick.
    const missingNow: ReadonlySet<string> =
      last && offeredModelsRef.current.has(last) && !valid.has(last)
        ? new Set([last])
        : new Set()
    setConversations((prev) => {
      const next = applyCatalogModelFallback(
        prev,
        valid,
        fallback,
        interim,
        draftModel,
        missingNow,
        (c) => isWrittenRef.current(c) && !seatedRef.current.has(c.id),
        draftLevel,
      )
      if (!preferred) {
        next.forEach((c, i) => {
          if (c.draft && c.model !== prev[i].model) seatedRef.current.add(c.id)
        })
      }
      return next
    })
    // The person's last model is kept even when this read lacks it (a
    // provider still starting, a key being re-entered): new chats and the
    // open unsent draft skip it while it is missing and return to it once
    // it is back.
  }, [catalogSig, catalogReady, preferredModel, firstCatalogKey])

  useEffect(() => {
    if (chatWindowSession() === null) saveActiveId(activeId)
  }, [activeId])

  /* The sidebar's conversations: every record but an archived
     conversation's sessions, which stay readable for a panel that shows
     them (chat-archive §7). */
  const listedConversations = useMemo(() => {
    void archiveVersion
    return visibleConversations(conversations, archiveRef.current)
  }, [conversations, archiveVersion])

  const beginArchivedRead = useCallback(() => {
    const began = archiveReadBegins(archiveRef.current)
    const place = places.beginRead()
    const deletesBefore = deletesRef.current.count
    return (metas: readonly SessionMeta[]) => {
      const archive = archiveRef.current
      const present = metas.filter(
        (meta) =>
          !missingSessionLookupGenerationRef.current.has(meta.session_id) &&
          (deletesRef.current.at.get(meta.session_id) ?? 0) <= deletesBefore,
      )
      for (const meta of present) {
        rememberParentLink(archive, meta.session_id, meta.metadata, began)
        applyArchiveRead(archive, meta.session_id, true, began)
      }
      setArchiveVersion(archive.version)
      place(present)
      setConversations((prev) => mergeSessionListSnapshot(prev, present))
    }
  }, [places])
  const activeIdRef = useRef(activeId)
  activeIdRef.current = activeId
  /** Keep a chat open that is in the archive, or below a chat in it. */
  const keepArchivedOpen = useCallback((id: string) => {
    if (
      heldSessionInArchivedTree(
        archiveRef.current,
        conversationsRef.current,
        id,
      )
    )
      setOpenArchivedId(id)
  }, [])
  const {
    archived: archivedConversations,
    outweighs: archiveOutweighs,
    readFromTop: archiveReadFromTop,
  } = useArchivedConversations({
    enabled: serverEnabled === true,
    conversations,
    listed: listedConversations,
    listReads,
    isArchived: useCallback(
      (id: string) => archiveRef.current.roots.has(id),
      [],
    ),
    note: useCallback(
      (id: string, archived: boolean) => {
        const archive = archiveRef.current
        const flipped = applyArchiveRead(
          archive,
          id,
          archived,
          archiveReadBegins(archive),
        )
        setArchiveVersion(archive.version)
        if (flipped && archived && activeIdRef.current)
          keepArchivedOpen(activeIdRef.current)
      },
      [keepArchivedOpen],
    ),
    beginRead: beginArchivedRead,
    onUnarchived: restoreArchivedTree,
    readAgain: lookupSessionMeta,
  })
  archiveOutweighsRef.current = archiveOutweighs
  archiveReadFromTopRef.current = archiveReadFromTop

  const { settling, snoozing, grouping, pinning, placed, sleepsThrough } =
    useChatPlacement({
      places,
      enabled: serverEnabled === true,
      listReads,
      isArchived: useCallback(
        (id: string) => archiveRef.current.roots.has(id),
        [],
      ),
      archiveVersion,
      beginRead: beginSessionRead,
      readAgain: lookupSessionMeta,
    })
  sleepsThroughRef.current = sleepsThrough
  const reading = useChatReading({
    reads: places.reads,
    enabled: serverEnabled === true,
    // A chat from before `status_since` gets one with its first mark.
    onMarked: useCallback(
      ({ session_id, status_since }: SessionMeta) => {
        const held = conversationsRef.current.find((c) => c.id === session_id)
        if (held && held.statusChangedAt === undefined)
          patchConversation(session_id, (c) => ({
            ...c,
            statusChangedAt: status_since,
          }))
      },
      [patchConversation],
    ),
  })
  const draftGroups = useDraftGroups(conversations, grouping.assign)
  const { set: setDraftGroup } = draftGroups
  const placedConversations = useMemo(
    () => placed(listedConversations),
    [placed, listedConversations],
  )
  const placedRecords = useMemo(
    () => placed(conversations),
    [placed, conversations],
  )
  const placedArchive = useMemo(
    () => ({
      ...archivedConversations,
      chats: placed(archivedConversations.chats),
      below: placed(archivedConversations.below),
    }),
    [placed, archivedConversations],
  )

  /** What the active pointer can stand on. */
  const openable = useMemo(() => {
    const { chats, below } = archivedConversations
    const kept = [...chats, ...below].find((c) => c.id === openArchivedId)
    return kept ? [...listedConversations, kept] : listedConversations
  }, [listedConversations, archivedConversations, openArchivedId])
  // Back in the list it is a chat like any other, also when it is archived
  // again somewhere else.
  useEffect(() => {
    if (listedConversations.some((c) => c.id === openArchivedId))
      setOpenArchivedId(null)
  }, [listedConversations, openArchivedId])

  /* Ensure there's always a sensible "active" pointer at the start: a chat
     archived elsewhere hands the active pointer to another one. */
  useEffect(() => {
    const next = resolveActiveConversationId({
      conversationIds: openable.map((c) => c.id),
      activeId,
      pendingSelectId: pendingSelectIdRef.current,
    })
    pendingSelectIdRef.current = next.pendingSelectId
    if (next.activeId !== activeId) setActiveId(next.activeId)
  }, [openable, activeId])

  const active = useMemo(
    () => openable.find((c) => c.id === activeId) ?? null,
    [openable, activeId],
  )
  const placedActive = useMemo(
    () => active && placed([active])[0],
    [active, placed],
  )
  const missingConversationIds = useMemo(
    () => new Set(missingSessionIds),
    [missingSessionIds],
  )

  /** A new chat as this browser starts one: its last model, effort and speed. */
  const startChat = (draft?: NewDraft): Conversation =>
    emptyConversation(
      startingModel(
        loadLastModel(offeredNow(catalogSig)),
        offeredNow(catalogSig),
        preferredModel,
        firstCatalogKey,
      ),
      loadLastThinkingLevel(offeredNow(catalogSig)) ?? DEFAULT_THINKING_LEVEL,
      draft,
      loadLastSpeed() ?? DEFAULT_SPEED,
    )
  const startChatRef = useRef(startChat)
  startChatRef.current = startChat
  const handToSessionRef = useRef(
    async (_id: string, _text: string, _files: Attachment[]) => {},
  )
  const {
    isWritten,
    keepText: keepUnsentText,
    keepChips: keepUnsentChips,
    takeAway: takeUnsentAway,
    letGo: letUnsentGo,
    beginSend: beginFirstSend,
    endSend: endFirstSend,
  } = useUnsentChats({
    conversations,
    conversationsRef,
    setConversations,
    draftTextsRef,
    draftAttachmentsRef,
    blank: useCallback(() => startChatRef.current(), []),
    handToSession: useCallback(
      (id: string, text: string, files: Attachment[]) =>
        handToSessionRef.current(id, text, files),
      [],
    ),
    isOpen: useCallback((id: string) => watchCountsRef.current.has(id), []),
    notice: useCallback(
      (id: string, content: string) =>
        patchConversation(id, (c) => ({
          ...c,
          messages: [
            ...c.messages,
            {
              id: uid(),
              role: 'system',
              content,
              tone: 'warn',
              createdAt: Date.now(),
            },
          ],
        })),
      [patchConversation],
    ),
  })
  isWrittenRef.current = isWritten
  letUnsentGoRef.current = letUnsentGo

  const createNew = useCallback(
    (draft?: NewDraft) => {
      // A chat picked before that is still being read must not come back.
      pendingSelectIdRef.current = null
      // A blank draft is the new chat already: hand it back instead of piling
      // up empty ones, and put the caret in it.
      const pending = draft
        ? undefined
        : blankDraft(conversationsRef.current, activeId, isWritten)
      // Leaving a chat whose send never got to go (a setup wizard example)
      // voids that send: it stays as a draft and never goes by itself later.
      if (!draft && activeId) claimDraftSend(activeId)
      if (pending) {
        // Left in another chat's folder: a plain new chat starts in its own.
        // One that still holds the task it was opened for stays what it is.
        const isLeft =
          pending.keepFolder ||
          (pending.ownWorktree &&
            !(
              draftTextsRef.current.get(pending.id) ?? pending.draftText
            )?.trim())
        if (isLeft && pending.id !== activeId)
          patchConversation(pending.id, (c) => ({
            ...c,
            workingDir: null,
            projectId: undefined,
            sessionMetadata: patchSessionMetadata(c.sessionMetadata, {
              project_id: undefined,
            }),
            keepFolder: undefined,
            ownWorktree: undefined,
          }))
        // The blank one may have been meant for a group.
        setDraftGroup(pending.id, undefined)
        // A notice is about the words or files that were in the box, or names files
        // that are not. This box is empty: there is nothing it could be about.
        if (pending.messages.length > 0) {
          patchConversation(pending.id, (c) => ({
            ...c,
            messages: c.messages.filter(
              (m) => m.role === 'system' && m.namesFiles,
            ),
          }))
        }
        setActiveId(pending.id)
        // Not on a phone: as when a chat opens, its keyboard waits for a tap.
        if (hasDesktopPointer()) requestComposerFocus()
        return pending.id
      }
      const next = startChatRef.current(draft)
      if (!loadLastModel() && !preferredModel) seatedRef.current.add(next.id)
      // At once: its folder, project and files are often set in the same tick.
      conversationsRef.current = [next, ...conversationsRef.current]
      setConversations((list) => [next, ...list])
      setActiveId(next.id)
      return next.id
    },
    [activeId, preferredModel, isWritten, patchConversation, setDraftGroup],
  )

  const discardDraft = useCallback(
    (id: string) => {
      // While its text is still there, so it isn't taken for a blank one.
      const open = activeId === id
      const chat = conversationsRef.current.find((c) => c.id === id)
      if (!chat || !isUnsent(chat) || !isWritten(chat)) return null
      const replacement = open ? createNew() : null
      const taken = takeUnsentAway(id)
      if (!taken) return null
      markConversationMissing(id)
      return {
        replacement,
        undo: () => {
          if (!taken.undo()) return
          clearConversationMissing(id)
          // Back into it, unless the person has gone elsewhere since.
          setActiveId((current) =>
            replacement !== null && current === replacement ? id : current,
          )
        },
        commit: () => {
          taken.commit()
          void releaseConsoleClaimIfAny(id)
        },
      }
    },
    [
      activeId,
      createNew,
      isWritten,
      takeUnsentAway,
      markConversationMissing,
      clearConversationMissing,
    ],
  )

  const restoreDraft = useCallback(
    (id: string, draft: { text: string; title?: string }) => {
      if (conversationsRef.current.some((c) => c.id === id)) return
      deletedRef.current.delete(id)
      const offered = offeredNow(catalogSig)
      const restored: Conversation = {
        ...emptyConversation(
          startingModel(
            loadLastModel(offered),
            offered,
            preferredModel,
            firstCatalogKey,
          ),
          loadLastThinkingLevel(offered) ?? DEFAULT_THINKING_LEVEL,
          // What this browser typed in it since beats the text it was opened with.
          loadDraftText(id) === undefined
            ? { ...draft, placed: true }
            : { ...draft, text: loadDraftText(id) ?? '' },
          loadLastSpeed() ?? DEFAULT_SPEED,
        ),
        id,
      }
      setConversations((list) =>
        list.some((c) => c.id === id)
          ? list
          : [withPick(restored, id), ...list],
      )
      clearConversationMissing(id)
    },
    [preferredModel, catalogSig, firstCatalogKey, clearConversationMissing],
  )

  const addDraft = useCallback((draft: Conversation) => {
    const add = (list: Conversation[]) =>
      list.some((c) => c.id === draft.id)
        ? list.map((c) =>
            c.id === draft.id && c.draft ? { ...c, title: draft.title } : c,
          )
        : [draft, ...list]
    // At once: its first message is often sent in the same tick.
    conversationsRef.current = add(conversationsRef.current)
    setConversations(add)
  }, [])

  const hasConversation = useCallback(
    (id: string) => conversationsRef.current.some((c) => c.id === id),
    [],
  )

  const select = useCallback(
    (id: string) => {
      keepArchivedOpen(id)
      pendingSelectIdRef.current = id
      setActiveId(id)
    },
    [keepArchivedOpen],
  )

  const bumpWatchLifecycle = useCallback((id: string) => {
    bumpSessionWatchEpoch(watchLifecycleEpochsRef.current, id)
    setWatchLifecycleRevision((revision) => revision + 1)
  }, [])

  const watchConversation = useCallback(
    (rawId: string) => {
      const id = rawId.trim()
      if (!id) return () => {}
      const counts = watchCountsRef.current
      const previousCount = counts.get(id) ?? 0
      counts.set(id, previousCount + 1)
      if (previousCount === 0) {
        bumpWatchLifecycle(id)
        setWatchedSessionIds((current) =>
          current.includes(id) ? current : [...current, id],
        )
        draftBreakRef.current?.opened(id)
        const known = conversationsRef.current.find(
          (conversation) => conversation.id === id,
        )
        if (serverEnabled && (!known || known.announced)) {
          // A persisted panel can deep-link to a session outside the bounded
          // directory list. Resolve it directly instead of leaving the panel
          // blank forever. One that is only announced saves no draft before
          // its record is read, and closing it dropped that read.
          lookupSessionMeta(id, { requireWatched: true, retries: 2 })
        }
      }

      let released = false
      return () => {
        if (released) return
        released = true
        const currentCount = counts.get(id) ?? 0
        if (currentCount > 1) {
          counts.set(id, currentCount - 1)
          return
        }
        counts.delete(id)
        // A send that never got to go stays unsent once the person leaves the
        // chat. A turn later: a panel may only be mounting again.
        setTimeout(() => {
          if (!counts.has(id)) claimDraftSend(id)
        }, 0)
        bumpWatchLifecycle(id)
        invalidateSessionMetaLookup(id)
        cancelHydrationRunsForSessions(
          [id],
          hydrationRunsRef.current,
          hydrationBuffersRef.current,
        )
        transcriptSubscriptionsRef.current.get(id)?.()
        transcriptSubscriptionsRef.current.delete(id)
        transcriptSubscriptionEpochsRef.current.delete(id)
        const retryTimer = hydrationRetryTimersRef.current.get(id)
        if (retryTimer) clearTimeout(retryTimer)
        hydrationRetryTimersRef.current.delete(id)
        patchConversation(id, (conversation) =>
          !conversation.draft && conversation.hydrated
            ? { ...conversation, hydrated: false }
            : conversation,
        )
        setWatchedSessionIds((current) =>
          current.filter((sessionId) => sessionId !== id),
        )
      }
    },
    [
      serverEnabled,
      bumpWatchLifecycle,
      invalidateSessionMetaLookup,
      lookupSessionMeta,
      patchConversation,
    ],
  )

  /** Sessions with a write queued for this tick: the title it carries, and
   *  the non-console metadata it set (a patch-meta write names those keys). */
  const metaWriteQueueRef = useRef(
    new Map<string, { title?: string; patch: Record<string, unknown> }>(),
  )
  /** Each session's last metadata write, so the next one waits for it. */
  const metaWriteChainRef = useRef(new Map<string, Promise<void>>())

  /* Every edit of one tick lands as ONE write, built after the last of them:
     a model pick also sets that model's effort (two setters, one handler),
     and a write built between the two would carry only half of the pick.
     Writes for one session go out one at a time and each is built when it
     goes, from the live mirror: set-meta replaces the stored metadata
     wholesale, so an automatic heading that was still in flight can never
     land after (and undo) a rename, and a write that waited carries the
     latest title and `title_manual`, not the ones of its own tick. What it set
     besides comes along: the event of the write before it replaces the mirror's
     metadata, and there it would be missing. */
  const writeMeta = useCallback(
    (id: string, title?: string, patch: Record<string, unknown> = {}) => {
      const queue = metaWriteQueueRef.current
      const queued = queue.get(id)
      if (queued) {
        if (title) queued.title = title
        Object.assign(queued.patch, patch)
        return
      }
      queue.set(id, { title, patch: { ...patch } })
      queueMicrotask(() => {
        const entry = queue.get(id)
        queue.delete(id)
        const queuedTitle = entry?.title
        const own = entry?.patch ?? {}
        if (!serverEnabled) return
        const chains = metaWriteChainRef.current
        const write = (chains.get(id) ?? Promise.resolve()).then(async () => {
          const conv = conversationsRef.current.find((c) => c.id === id)
          if (!conv || conv.draft) return
          // A read-only session keeps its metadata; only a rename is written.
          if (conv.sessionMetadata?.read_only === true && !queuedTitle) return
          // A write that waited carries the latest title, not its tick's.
          const title = queuedTitle ? conv.title || queuedTitle : undefined
          const full = metadataForWrite({
            ...conv,
            sessionMetadata: patchSessionMetadata(conv.sessionMetadata, own),
          })
          const written = getChatCapabilities().patchMeta
            ? patchSessionMeta({
                session_id: id,
                ...(title ? { title } : {}),
                ...(conv.sessionMetadata?.read_only === true
                  ? {}
                  : consoleMetadataPatch(full, Object.keys(own))),
              })
            : setSessionMeta({
                session_id: id,
                ...(title ? { title } : {}),
                metadata: await metadataForReplace(
                  id,
                  () => {
                    const now = conversationsRef.current.find(
                      (c) => c.id === id,
                    )
                    return (
                      now && {
                        ...now,
                        sessionMetadata: patchSessionMetadata(
                          now.sessionMetadata,
                          own,
                        ),
                      }
                    )
                  },
                  new Set(Object.keys(own)),
                ),
              })
          await Promise.resolve(written).catch((err) => {
            if (import.meta.env.DEV)
              console.warn('[conversations] set_meta failed', err)
          })
        })
        chains.set(id, write)
        void write.then(() => {
          if (chains.get(id) === write) chains.delete(id)
        })
      })
    },
    [serverEnabled],
  )

  /* Metadata setters edit through here. The live mirror moves now instead of
     at the next render, so a second edit in the same tick builds on this one
     and the write sees both: a write built from the render's `conversations`
     re-sent the pre-pick model right after the pick. */
  const editMeta = useCallback(
    (
      id: string,
      edit: (c: Conversation) => Conversation,
      title?: string,
      patch?: Record<string, unknown>,
    ) => {
      conversationsRef.current = conversationsRef.current.map((c) =>
        c.id === id ? edit(c) : c,
      )
      patchConversation(id, edit)
      writeMeta(id, title, patch)
    },
    [patchConversation, writeMeta],
  )

  const rename = useCallback(
    (id: string, title: string) => {
      const trimmed = title.trim()
      const edit = (c: Conversation) =>
        applyConversationMetadataPatch(c, {
          title: trimmed || c.title,
          titleManual: true,
        })
      if (trimmed) editMeta(id, edit, trimmed)
      else patchConversation(id, edit)
    },
    [patchConversation, editMeta],
  )

  const moveChatsToProject = useCallback(
    async (ids: readonly string[], projectId: string) => {
      const before = new Map(
        conversationsRef.current
          .filter((c) => ids.includes(c.id))
          .map((c) => [c.id, c]),
      )
      const patchEach = (
        chats: Iterable<string>,
        edit: (c: Conversation) => Conversation,
      ) => {
        const patched = new Set(chats)
        conversationsRef.current = conversationsRef.current.map((c) =>
          patched.has(c.id) ? edit(c) : c,
        )
        for (const id of patched) patchConversation(id, edit)
      }
      const inProject = (c: Conversation): Conversation => ({
        ...c,
        projectId,
        sessionMetadata: {
          ...(c.sessionMetadata ?? {}),
          project_id: projectId,
        },
      })
      patchEach(before.keys(), inProject)
      const sent = ids.filter((id) => !before.get(id)?.draft)
      if (!serverEnabled || sent.length === 0) return
      try {
        await assignProject(sent, projectId)
      } catch (err) {
        patchEach(before.keys(), (c) => {
          const was = before.get(c.id)
          // The engine told of it meanwhile: that is how it is.
          if (c.serverMetadataUpdatedAt !== was?.serverMetadataUpdatedAt)
            return c
          return {
            ...c,
            projectId: was?.projectId,
            sessionMetadata: patchSessionMetadata(c.sessionMetadata, {
              project_id: was?.projectId,
            }),
          }
        })
        // It writes one after the other, sub-agents too: some may be there.
        for (const id of sent) {
          const asked = conversationsRef.current.find((c) => c.id === id)
          void getSession(id).then(
            (session) => {
              if (session?.metadata?.project_id !== projectId) return
              // What the engine told since the question is newer.
              patchEach([id], (c) =>
                c.serverMetadataUpdatedAt === asked?.serverMetadataUpdatedAt
                  ? inProject(c)
                  : c,
              )
            },
            () => undefined,
          )
        }
        throw err
      }
    },
    [serverEnabled, patchConversation],
  )

  /** One chat's moves go one after the other: an undo never overtakes what it
   *  takes back. `settled` is the project the last one that went through set. */
  const projectMoves = useRef(
    new Map<string, { settled: string | undefined; waiting: number }>(),
  )
  const [inProjectTurn] = useState(chainByKey)
  const moveToProject = useCallback(
    async (id: string, projectId: string) => {
      const find = () => conversationsRef.current.find((c) => c.id === id)
      const conv = find()
      if (!conv) return
      const show = (
        project_id: string | undefined,
        expected?: Conversation,
      ) => {
        const edit = (c: Conversation): Conversation => {
          if (
            expected &&
            (c.serverMetadataUpdatedAt !== expected.serverMetadataUpdatedAt ||
              c.projectId !== expected.projectId)
          )
            return c
          return {
            ...c,
            projectId: project_id,
            sessionMetadata: patchSessionMetadata(c.sessionMetadata, {
              project_id,
            }),
          }
        }
        conversationsRef.current = conversationsRef.current.map((c) =>
          c.id === id ? edit(c) : c,
        )
        patchConversation(id, edit)
      }
      const moves = projectMoves.current.get(id) ?? {
        settled: conv.projectId,
        waiting: 0,
      }
      show(projectId)
      if (!serverEnabled || conv.draft) return
      moves.waiting += 1
      projectMoves.current.set(id, moves)
      try {
        await inProjectTurn(id, () => assignProject([id], projectId))
        moves.settled = projectId
      } catch (err) {
        // Moved again since, it shows where that takes it.
        const current = find()
        if (
          moves.waiting === 1 &&
          current?.projectId === projectId &&
          current.serverMetadataUpdatedAt === conv.serverMetadataUpdatedAt
        ) {
          show(moves.settled, current)
          // A sub-agent may have failed after the main chat moved.
          const asked = find()
          void getSession(id).then(
            (session) => {
              if (asked && session?.metadata?.project_id === projectId)
                show(projectId, asked)
            },
            () => undefined,
          )
        }
        throw err
      } finally {
        moves.waiting -= 1
        if (moves.waiting === 0) projectMoves.current.delete(id)
      }
    },
    [serverEnabled, patchConversation, inProjectTurn],
  )

  const saveDetails = useCallback(
    async (id: string, draft: ConversationDetailsDraft) => {
      const conv = conversationsRef.current.find((c) => c.id === id)
      if (!conv) return
      const patch = buildDetailsPatch(conv, draft)
      if (patch) {
        const edit = (c: Conversation): Conversation => {
          const sessionMetadata = applyPatchToMetadata(c.sessionMetadata, patch)
          return {
            ...c,
            ...(patch.title ? { title: patch.title, titleManual: true } : {}),
            sessionMetadata,
            updatedAt: Date.now(),
          }
        }
        conversationsRef.current = conversationsRef.current.map((c) =>
          c.id === id ? edit(c) : c,
        )
        patchConversation(id, edit)
        if (serverEnabled && !conv.draft) {
          const head = {
            session_id: id,
            ...(patch.title ? { title: patch.title } : {}),
          }
          if (getChatCapabilities().patchMeta) {
            await patchSessionMeta({
              ...head,
              set: patch.set,
              ...(patch.unset.length ? { unset: patch.unset } : {}),
            })
          } else {
            await setSessionMeta({
              ...head,
              metadata: await metadataForReplace(id, () =>
                conversationsRef.current.find((c) => c.id === id),
              ),
            })
          }
        }
      }
      if (draft.projectId !== (conv.projectId ?? 'none')) {
        await moveToProject(id, draft.projectId)
      }
    },
    [serverEnabled, patchConversation, moveToProject],
  )

  const setClaudeAccount = useCallback(
    async (id: string, account: string | null) => {
      const conv = conversationsRef.current.find((c) => c.id === id)
      if (!conv) return
      const previous = conv.sessionMetadata?.claude_account
      const write =
        (value: unknown) =>
        (c: Conversation): Conversation => ({
          ...c,
          sessionMetadata: patchSessionMetadata(c.sessionMetadata, {
            claude_account: value ?? undefined,
          }),
        })
      conversationsRef.current = conversationsRef.current.map((c) =>
        c.id === id ? write(account)(c) : c,
      )
      patchConversation(id, write(account))
      if (!serverEnabled || conv.draft) return
      try {
        await setConversationAccount(id, account)
      } catch (err) {
        conversationsRef.current = conversationsRef.current.map((c) =>
          c.id === id ? write(previous)(c) : c,
        )
        patchConversation(id, write(previous))
        throw err
      }
    },
    [serverEnabled, patchConversation],
  )

  const remove = useCallback(
    async (id: string, options?: DeleteSessionTreeOptions): Promise<void> => {
      const conv = conversationsRef.current.find((c) => c.id === id)
      // A removed new chat takes its saved text with it, never another's.
      if (conv?.draft) {
        letUnsentGo(id)
        retireChatDraftSeed(id)
      }
      // Unknown ids must still reach the idempotent backend: session::on-deleted
      // can arrive while the dialog is open or before a failed wait is retried.
      const deletedIds = new Set(
        !serverEnabled || conv?.draft
          ? [id]
          : (await deleteSessionTree(id, options)).deleted_session_ids,
      )
      // Never infer descendants from the bounded sidebar directory. Only the
      // completed backend snapshot authorizes this operation's local cleanup.
      // First, while their titles are still known.
      for (const deletedId of deletedIds)
        tellMentionsOfDelete(conversationsRef.current, deletedId)
      for (const deletedId of deletedIds) deletedRef.current.add(deletedId)
      const kept = (c: Conversation) => !deletedIds.has(c.id)
      // At once: a chat that is just starting asks before it sends.
      conversationsRef.current = conversationsRef.current.filter(kept)
      setConversations((list) => list.filter(kept))
      if (serverEnabled) forgetSavedChats([...deletedIds])
      for (const deletedId of deletedIds) {
        forgetOlderConversation(deletedId)
        stopChatStart(deletedId)
        dropSetup(deletedId)
        releaseMessage(deletedId)
        dismissBackgroundNotice(deletedId)
        markConversationMissing(deletedId)
        invalidateSessionMetaLookup(deletedId)
        pendingCompletionBellRef.current.delete(deletedId)
        missingSessionLookupGenerationRef.current.set(deletedId, {
          lookupGeneration:
            sessionMetaLookupGenerationRef.current.get(deletedId) ?? 0,
          directoryRefreshGeneration: directoryRefreshGenerationRef.current,
        })
        cancelHydrationRunsForSessions(
          [deletedId],
          hydrationRunsRef.current,
          hydrationBuffersRef.current,
        )
        transcriptSubscriptionsRef.current.get(deletedId)?.()
        transcriptSubscriptionsRef.current.delete(deletedId)
        transcriptSubscriptionEpochsRef.current.delete(deletedId)
        const retryTimer = hydrationRetryTimersRef.current.get(deletedId)
        if (retryTimer) clearTimeout(retryTimer)
        hydrationRetryTimersRef.current.delete(deletedId)
        revisionsRef.current.delete(deletedId)
        forgetDraftsOf(deletedId)
        draftSync.forgetDraft(deletedId)
        publishLiveDraft(deletedId, undefined)
        replacedCopiesRef.current.delete(deletedId)
        void forgetChat(deletedId).catch(() => {})
        draftUploadChainRef.current.delete(deletedId)
        draftSaveRunRef.current.delete(deletedId)
        writtenHereRef.current.delete(deletedId)
        keptDraftsRef.current.delete(deletedId)
        loadedDraftFilesRef.current.delete(deletedId)
        if (pendingSelectIdRef.current === deletedId)
          pendingSelectIdRef.current = null
        // Deletion is confirmed; release only claims for the reported subtree.
        void releaseConsoleClaimIfAny(deletedId)
      }
      setActiveId((current) =>
        current && deletedIds.has(current) ? null : current,
      )
    },
    [
      serverEnabled,
      draftSync,
      invalidateSessionMetaLookup,
      markConversationMissing,
      letUnsentGo,
      forgetOlderConversation,
    ],
  )

  const setModel = useCallback(
    (id: string, model: ModelId) => {
      seatedRef.current.delete(id)
      editMeta(id, (c) =>
        applyConversationMetadataPatch(
          c.model === model ? picked(c) : pickedModel(c),
          { model },
        ),
      )
      saveLastModel(model)
    },
    [editMeta],
  )

  const startArrived = useCallback(
    (id: string, start: { model?: ModelId; workingDir?: string }) =>
      editMeta(id, (c) => applyConversationMetadataPatch(c, start)),
    [editMeta],
  )

  const setThinkingLevel = useCallback(
    (id: string, thinkingLevel: ThinkingLevel) => {
      editMeta(id, (c) =>
        picked(applyConversationMetadataPatch(c, { thinkingLevel })),
      )
      saveLastThinkingLevel(thinkingLevel)
    },
    [editMeta],
  )

  const setSpeed = useCallback(
    (id: string, speed: SpeedLevel) => {
      editMeta(id, (c) => picked(applyConversationMetadataPatch(c, { speed })))
      saveLastSpeed(speed)
    },
    [editMeta],
  )

  const setModelOptions = useCallback(
    (id: string, modelOptions: ProviderOptionSelection[] | undefined) =>
      editMeta(id, (c) =>
        picked(applyConversationMetadataPatch(c, { modelOptions })),
      ),
    [editMeta],
  )

  const setMemoryBank = useCallback(
    (id: string, memoryBank: string | null) =>
      editMeta(id, (c) => applyConversationMetadataPatch(c, { memoryBank })),
    [editMeta],
  )

  // Same writer as model/thinking, so a worker control and the console never
  // race on the wholesale metadata replace.
  const setSessionMetadata = useCallback(
    (id: string, patch: Record<string, unknown>) =>
      editMeta(
        id,
        (c) => ({
          ...c,
          sessionMetadata: patchSessionMetadata(c.sessionMetadata, patch),
          updatedAt: Date.now(),
        }),
        undefined,
        patch,
      ),
    [editMeta],
  )

  const setSystemPrompt = useCallback(
    (id: string, systemPrompt: SystemPromptState) =>
      editMeta(id, (c) => applyConversationMetadataPatch(c, { systemPrompt })),
    [editMeta],
  )

  /** An unsent chat off the default for new chats, on what was used last. */
  const onLastUsed = useCallback(
    (c: Conversation): Conversation => {
      const offered = offeredNow(catalogSig)
      return {
        ...c,
        harness: getHarnessCatalog().default,
        model: startingModel(
          loadLastModel(offered),
          offered,
          preferredModel,
          firstCatalogKey,
        ),
        thinkingLevel: loadLastThinkingLevel(offered) ?? DEFAULT_THINKING_LEVEL,
        speed: loadLastSpeed() ?? DEFAULT_SPEED,
        modelOptions: undefined,
        seatedBy: undefined,
      }
    },
    [catalogSig, preferredModel, firstCatalogKey],
  )

  const setAgentProfile = useCallback(
    (
      id: string,
      agentProfile: AgentProfileSnapshot | undefined,
      options?: AgentProfileChangeOptions,
    ) => {
      // An automatic selection keeps the user's reasoning effort unless the
      // profile pins one; an explicit pick adopts the profile's (or resets).
      const adoptThinkingLevel =
        !!agentProfile &&
        (!options?.keepThinkingLevel || !!agentProfile.reasoningEffort)
      const patch: ConversationMetadataEdits = {
        agentProfile,
        ...(agentProfile?.model ? { model: agentProfile.model } : {}),
        ...(adoptThinkingLevel && agentProfile
          ? {
              thinkingLevel:
                agentProfile.reasoningEffort ?? DEFAULT_THINKING_LEVEL,
            }
          : {}),
      }
      editMeta(id, (c) =>
        applyConversationMetadataPatch(
          // A profile's own model comes without the default's options.
          agentProfile?.model && c.draft && c.seatedBy === 'default'
            ? onLastUsed(c)
            : c,
          patch,
        ),
      )
      if (agentProfile?.model) saveLastModel(agentProfile.model)
      if (adoptThinkingLevel && agentProfile) {
        saveLastThinkingLevel(
          agentProfile.reasoningEffort ?? DEFAULT_THINKING_LEVEL,
        )
      }
    },
    [editMeta, onLastUsed],
  )

  const setHarness = useCallback(
    (id: string, harness: string, model?: ModelId | null, byPerson = false) => {
      const edit = (c: Conversation): Conversation => {
        if (c.draft) {
          // Same harness, other model: a draft moving onto the harness's own
          // starting model, which is not the person's pick and is not saved as one.
          return byPerson ||
            c.harness !== harness ||
            c.model !== (model ?? null)
            ? {
                ...(byPerson ? pickedModel(c) : c),
                harness,
                model: model ?? null,
                // Another agent may have options of the same name.
                modelOptions:
                  conversationHarnessId(c) === harness
                    ? c.modelOptions
                    : undefined,
              }
            : c
        }
        if (conversationHarnessId(c) !== harness) {
          return {
            ...c,
            harness,
            model: model ?? null,
            thinkingLevel: DEFAULT_THINKING_LEVEL,
            speed: DEFAULT_SPEED,
            modelOptions: undefined,
          }
        }
        return !c.model && model ? { ...c, model } : c
      }
      // The switch cleared model, thinking_level and speed on the session; the
      // mirror moves now so a write in the same tick cannot send the old
      // agent's choice back.
      conversationsRef.current = conversationsRef.current.map((c) =>
        c.id === id ? edit(c) : c,
      )
      patchConversation(id, edit)
    },
    [patchConversation],
  )

  const seatNewChat = useCallback(
    (id: string, start: NewChatStart | null, byPerson = false) => {
      const edit = (c: Conversation): Conversation => {
        if (!c.draft || c.messages.length > 0) return c
        if (!byPerson && (c.seatedBy === 'picked' || c.agentProfile?.model))
          return c
        // A profile's own effort counts for more than the default's, and what
        // the person picked for more than both.
        const level =
          byPerson ||
          (start &&
            !takesProfiles(getHarnessCatalog(), start.selection.harness))
            ? undefined
            : c.agentProfile?.reasoningEffort
        if (!start)
          return c.seatedBy === 'default'
            ? { ...onLastUsed(c), ...(level ? { thinkingLevel: level } : {}) }
            : c
        const { harness, model, options } = start.selection
        const fields = chatFields(options)
        return {
          ...c,
          harness,
          model,
          thinkingLevel: level ?? fields.thinkingLevel,
          speed: fields.speed,
          modelOptions:
            fields.modelOptions.length > 0
              ? [...fields.modelOptions]
              : undefined,
          seatedBy: byPerson ? 'picked' : 'default',
        }
      }
      conversationsRef.current = conversationsRef.current.map((c) =>
        c.id === id ? edit(c) : c,
      )
      patchConversation(id, edit)
      if (byPerson && start) saveLastModel(start.selection.model)
    },
    [patchConversation, onLastUsed],
  )

  const setSkills = useCallback(
    (id: string, skills: string[] | undefined) => {
      const normalized = skills?.length ? skills : undefined
      editMeta(id, (c) =>
        applyConversationMetadataPatch(c, { skills: normalized }),
      )
    },
    [editMeta],
  )

  const setWorkingDir = useCallback(
    (
      id: string,
      dir: string | null,
      opts?: { remember?: boolean; keep?: boolean; ownWorktree?: boolean },
    ) => {
      const stored = conversationsRef.current.find(
        (c) => c.id === id,
      )?.sessionMetadata
      if (stored?.read_only === true) return
      const edit = (c: Conversation): Conversation => {
        const next: Conversation = {
          ...applyConversationMetadataPatch(c, { workingDir: dir }),
          workingDirPrefilled: undefined,
          keepFolder: opts?.keep || undefined,
          workingDirAwaits: undefined,
          ownWorktree: opts?.ownWorktree || undefined,
        }
        if (dir) {
          if (!next.noProject) return next
          // A folder picked for a "No project" draft ends its no-project state:
          // the chat goes by its folder again.
          const picked = { ...next, noProject: undefined }
          if (next.projectId !== NO_PROJECT) return picked
          const { project_id: _, ...sessionMetadata } =
            next.sessionMetadata ?? {}
          return { ...picked, projectId: undefined, sessionMetadata }
        }
        return next.sessionMetadata?.fs_scope === undefined
          ? next
          : {
              ...next,
              sessionMetadata: patchSessionMetadata(next.sessionMetadata, {
                fs_scope: undefined,
              }),
            }
      }
      editMeta(id, edit, undefined, { fs_scope: undefined })
      // DirectoryPicker persists before selection; this also covers working
      // directory changes initiated by extensions and other control surfaces.
      // The folder the harness made for this chat is no place for the next one.
      if (
        dir &&
        serverEnabled &&
        opts?.remember !== false &&
        dir !== ownFolder(stored)
      )
        void upsertSavedFolder(dir).catch(() => undefined)
      // Moving the working directory away from a console-claimed worktree
      // releases the claim (keepPath guards the pick-this-worktree flow,
      // which records the claim before updating the dir).
      void releaseConsoleClaimIfAny(id, { keepPath: dir })
    },
    [editMeta, serverEnabled],
  )

  const prefillWorkingDir = useCallback(
    (id: string, dir: string, awaits?: string) => {
      patchConversation(id, (c) =>
        c.draft && c.workingDir == null && !c.noProject
          ? {
              ...c,
              workingDir: dir,
              workingDirPrefilled: true,
              workingDirAwaits: awaits,
            }
          : c,
      )
    },
    [patchConversation],
  )

  const chooseNoProject = useCallback(
    (id: string) => {
      const current = conversationsRef.current.find((c) => c.id === id)
      if (!current?.draft) return
      // Through setWorkingDir so a claimed worktree is released as well.
      if (current.workingDir != null) setWorkingDir(id, null)
      conversationsRef.current = conversationsRef.current.map((c) =>
        c.id === id && c.draft
          ? { ...c, workingDir: null, noProject: true }
          : c,
      )
      patchConversation(id, (c) =>
        c.draft ? { ...c, workingDir: null, noProject: true } : c,
      )
    },
    [setWorkingDir, patchConversation],
  )

  const appendMessage = useCallback(
    (id: string, message: Message) => {
      const before = conversationsRef.current.find((c) => c.id === id)
      patchConversation(id, (c) =>
        c.sessionMetadata?.read_only === true
          ? c
          : appendMessageToConversation(c, message),
      )
      if (
        serverEnabled &&
        before &&
        before.sessionMetadata?.read_only !== true &&
        !before.titleManual &&
        message.role === 'user' &&
        !message.command &&
        !before.draft &&
        (before.sessionMetadata?.title_by ?? 'client') === 'client' &&
        hasNoAsk(before)
      ) {
        // The opening words hold the place until the harness names the chat.
        // A draft gets the same mark when `ensureSession` creates it.
        const title = deriveTitle(message.content)
        editMeta(
          id,
          (c) => ({
            ...c,
            title,
            sessionMetadata: {
              ...c.sessionMetadata,
              title_by: 'client',
              // The harness tells a rename by a title that isn't this one.
              title_left: title,
            },
          }),
          title,
          { title_by: 'client', title_left: title },
        )
      }
    },
    [patchConversation, editMeta, serverEnabled],
  )

  const updateMessage = useCallback(
    (
      id: string,
      messageId: string,
      patch: MessagePatch | ((message: Message) => MessagePatch),
    ) =>
      patchConversation(id, (c) => ({
        ...c,
        messages: applyMessagePatch(c.messages, messageId, patch),
        updatedAt: Date.now(),
      })),
    [patchConversation],
  )

  const settleUnsentMessage = useCallback(
    (id: string, messageId: string, options: { keepRow: boolean }) =>
      patchConversation(id, (c) => withoutUnsentMessage(c, messageId, options)),
    [patchConversation],
  )

  const compactConversation = useCallback(
    (id: string, marker: Message) =>
      patchConversation(id, (c) =>
        c.sessionMetadata?.read_only === true
          ? c
          : {
              ...c,
              messages: [marker],
              updatedAt: Date.now(),
            },
      ),
    [patchConversation],
  )

  /* One page-up per conversation at a time. The list's sentinel re-arms as
     soon as `loadingOlder` clears, so the set is what stops a second request
     from racing the first while React has not yet re-rendered the flag. */
  const olderLoadsRef = useRef(new Set<string>())

  const loadOlderMessages = useCallback(
    async (id: string, opts?: { untilEntryId?: string }) => {
      if (!serverEnabled || olderLoadsRef.current.has(id)) return
      const conv = conversationsRef.current.find((c) => c.id === id)
      const history = conv?.history
      if (!conv || conv.draft || !history?.hasMore || !history.oldestEntryId)
        return
      const before = history.oldestEntryId
      olderLoadsRef.current.add(id)
      patchConversation(id, (c) =>
        c.history
          ? {
              ...c,
              history: { ...c.history, loadingOlder: true, error: undefined },
            }
          : c,
      )
      try {
        const page = await fetchTranscriptTail(id, {
          limit: TRANSCRIPT_OLDER_PAGE_LIMIT,
          briefResults: briefFunctions(),
          beforeEntryId: before,
          ...(opts?.untilEntryId ? { untilEntryId: opts.untilEntryId } : {}),
        })
        patchConversation(id, (c) => {
          // The window moved under the read (a re-hydration reset its
          // anchor): this page no longer joins onto what is held.
          if (c.history?.oldestEntryId !== before) return c
          return {
            ...c,
            messages: prependTranscript(c.messages, page.items, id),
            history: {
              hasMore: page.hasMore,
              oldestEntryId: page.oldestEntryId ?? before,
            },
          }
        })
      } catch (err) {
        if (isInvalidCursorError(err)) {
          // A deep-link anchor that is not on the path is a miss, not a moved
          // leaf: the request is best-effort and its owner gives up on its
          // own. Only a plain page-up whose anchor vanished reloads.
          if (opts?.untilEntryId) {
            patchConversation(id, (c) =>
              c.history
                ? { ...c, history: { ...c.history, loadingOlder: false } }
                : c,
            )
          } else {
            patchConversation(id, (c) => ({
              ...c,
              hydrated: false,
              history: undefined,
            }))
          }
        } else {
          patchConversation(id, (c) =>
            c.history
              ? {
                  ...c,
                  history: {
                    ...c.history,
                    loadingOlder: false,
                    error: errText(err),
                  },
                }
              : c,
          )
        }
        if (import.meta.env.DEV) {
          console.warn('[conversations] older page failed', id, err)
        }
      } finally {
        olderLoadsRef.current.delete(id)
      }
    },
    [serverEnabled, patchConversation],
  )

  /** Entry ids a range read is fetching, per conversation, with the read's
      outcome so an overlapping caller can wait on it instead of asking again.
      One that needs an entry whole does not wait on a read for closed rows. */
  const activityLoadsRef = useRef(
    new Map<string, Map<string, { read: Promise<boolean>; closed: boolean }>>(),
  )

  const loadActivityEntries = useCallback(
    async (id: string, entryIds: string[], opts?: { closed?: boolean }) => {
      if (!serverEnabled || entryIds.length === 0) return false
      const closed = opts?.closed === true
      let inflight = activityLoadsRef.current.get(id)
      if (!inflight) {
        inflight = new Map()
        activityLoadsRef.current.set(id, inflight)
      }
      const wanted: string[] = []
      const outcomes: Promise<boolean>[] = []
      for (const entryId of new Set(entryIds)) {
        const running = inflight.get(entryId)
        if (running && (closed || !running.closed)) outcomes.push(running.read)
        else wanted.push(entryId)
      }
      if (wanted.length > 0) {
        const load = { closed, read: Promise.resolve(false) }
        load.read = (async () => {
          try {
            const readEntries = (entryIds: string[]) =>
              fetchTranscriptRange(
                id,
                { entryIds },
                { briefResults: closed ? briefFunctions() : [] },
              )
            const items = await readEntries(wanted)
            // A result that changed while it was read: the row has heard of
            // the change, and what came is from before.
            const now = conversationsRef.current.find((c) => c.id === id)
            const outdated = items.flatMap(({ entry_id, revision }) =>
              now?.messages.some(
                (m) =>
                  m.role === 'function-call' &&
                  m.resultEntryId === entry_id &&
                  revision !== undefined &&
                  revision < (m.resultRevision ?? 0),
              )
                ? [entry_id]
                : [],
            )
            if (outdated.length > 0)
              items.push(...(await readEntries(outdated)))
            // Whole entries replace their placeholders by entry id; a result
            // pairs into its row by call id. Nothing here marks running: the
            // rows are history, and their transient state was settled on read.
            patchConversation(id, (c) => {
              let messages = c.messages
              for (const item of items) {
                messages = applyEntryUpsert(messages, item, { sessionId: id })
              }
              return messages === c.messages ? c : { ...c, messages }
            })
            return true
          } catch (err) {
            if (import.meta.env.DEV) {
              console.warn('[conversations] activity entries failed', id, err)
            }
            return false
          } finally {
            for (const entryId of wanted)
              if (inflight.get(entryId) === load) inflight.delete(entryId)
            if (inflight.size === 0) activityLoadsRef.current.delete(id)
          }
        })()
        for (const entryId of wanted) inflight.set(entryId, load)
        outcomes.push(load.read)
      }
      return (await Promise.all(outcomes)).every(Boolean)
    },
    [serverEnabled, patchConversation],
  )

  /** New chats whose session is being made, or was. What is saved of them here
      goes with that, so it is not safe here any more. */
  const gettingSessionRef = useRef(new Set<string>())
  const queueDraftSaveRef = useRef<
    (id: string, patch: { text?: string; attachmentIds?: string[] }) => void
  >(() => {})
  const ensureSession = useCallback(
    async (id: string, titleHint?: string, start?: SessionStart) => {
      // As it is now: a worktree takes a while, and a name or a level picked
      // meanwhile counts.
      const draft = conversationsRef.current.find((c) => c.id === id)
      if (!serverEnabled) return
      if (!draft) throw new Error('this chat was deleted')
      // Stored with the session, so a reload finds the chat where it works.
      const conv = draft.draft ? { ...draft, ...start } : draft
      const metaUpdate = preSendMetaUpdate(conv)
      if (metaUpdate) {
        const pendingEdits = conv.legacySkillMigration?.edits
        try {
          await setSessionMeta(metaUpdate)
          patchConversation(id, (current) =>
            completePreSendMetaUpdate(current, pendingEdits),
          )
        } catch (err) {
          if (import.meta.env.DEV) {
            console.warn('[conversations] session::set-meta failed', err)
          }
          throw err
        }
        return
      }
      if (!conv.draft) return
      const title = conv.titleManual
        ? conv.title
        : titleHint
          ? deriveTitle(titleHint)
          : conv.title
      const harness = getChatCapabilities().harnesses
        ? (conv.harness ?? getHarnessCatalog().default)
        : DEFAULT_HARNESS_ID
      gettingSessionRef.current.add(id)
      try {
        const projectId = getChatCapabilities().projects
          ? newSessionProjectId(conv, getChatProjectsState().projects)
          : conv.projectId
        const resp = await ensureSessionApi({
          session_id: id,
          title,
          metadata: {
            ...metadataFor(conv),
            // These words only hold the place until the harness names the chat.
            ...(conv.titleManual
              ? {}
              : { title_by: 'client', title_left: title }),
            ...(projectId ? { project_id: projectId } : {}),
          },
          // A chat someone starts here is a user session; automations and
          // the e2e suite name their own kind when they create theirs.
          kind: 'user',
          // The harness the person picked (or the default), recorded by the
          // one that creates the session (chat harnesses D14).
          ...(getChatCapabilities().harnesses ? { harness } : {}),
        })
        // Deleted while the engine made it: nothing of it was there to delete.
        if (deletedRef.current.has(id)) {
          await deleteSessionTree(id).catch(() => undefined)
          throw new Error('this chat was deleted')
        }
        // The chat the person started last is what the next one starts on,
        // so a provider they chose sticks instead of falling back to a default.
        if (conv.model) saveLastModel(conv.model)
        if (conv.thinkingLevel) saveLastThinkingLevel(conv.thinkingLevel)
        // Not a Fast that is one of the model's options: another model's isn't.
        if (conv.speed && !namesSpeed(conv.modelOptions))
          saveLastSpeed(conv.speed)
        // Sent: the session holds its draft now, not this browser nor the
        // layout's seed. Words typed since are handed over by `useUnsentChats`.
        const typed = draftTextsRef.current.get(id)?.trim()
        const attached = draftAttachmentsRef.current.get(id)?.length ?? 0
        if ((!typed || typed === titleHint?.trim()) && attached === 0)
          letUnsentGo(id)
        retireChatDraftSeed(id)
        saveDraftPick(id, null)
        // It begins without a draft. Else one that another browser writes
        // later would look like words from here that were never saved.
        if (!lastSavedDraftRef.current.has(id))
          lastSavedDraftRef.current.set(id, { text: resp.meta.draft ?? '' })
        const sent = (c: Conversation): Conversation => ({
          ...mergeConversationMeta(
            { ...c, draft: false, hydrated: false },
            resp.meta,
          ),
          ...start,
          draft: false,
          // Leave the session un-hydrated: the transcript subscription only
          // mounts after this patch re-renders, so the first server events
          // can fire before the binding exists (at-most-once, no replay).
          // The hydration read-back then recovers anything missed; it folds
          // through applyEntryUpsert, so the optimistic user row and any
          // events that race the fetch survive.
          hydrated: false,
        })
        // At once: a message given back in the same tick is this session's
        // draft, not the new chat's.
        conversationsRef.current = conversationsRef.current.map((c) =>
          c.id === id ? sent(c) : c,
        )
        patchConversation(id, sent)
        // Typed while the chat started: the session keeps it from now on.
        saveNewDraftRef.current?.(id, conv.draftText)
      } catch (err) {
        gettingSessionRef.current.delete(id)
        if (import.meta.env.DEV) {
          console.warn('[conversations] session::ensure failed', err)
        }
        throw err
      }
    },
    [serverEnabled, patchConversation, letUnsentGo],
  )

  /** Messages the saved draft keeps besides (`keepUntilSent`), by chat. */
  const keptRef = useRef(
    new Map<
      string,
      { id: string; text: string; attachments: Attachment[] }[]
    >(),
  )
  const withKept = useCallback((draft: PendingDraft): PendingDraft => {
    const kept = keptRef.current.get(draft.id) ?? []
    if (kept.length === 0) return draft
    const ids = draft.attachmentIds
    return {
      id: draft.id,
      text: draftWithPulledBack(draft.text, kept),
      ...(ids
        ? {
            attachmentIds: [
              ...kept.flatMap((m) => draftAttachmentIds(m.attachments)),
              ...ids,
            ],
          }
        : {}),
    }
  }, [])

  /* Live mirror for the draft callbacks: they fire from debounce timers and
     editor events, where a stale `conversations` closure would misclassify a
     just-materialised session as still-local. */
  /** The session has a message that did not go out: words and files. */
  const letGoSaved = useCallback((id: string) => {
    if (!isReturned(id) || isChatStarting(id)) return
    // One read from the engine has no such mark at all.
    const chat = conversationsRef.current.find((c) => c.id === id)
    if (!chat || chat.draft) return
    const saved = lastSavedDraftRef.current.get(id)
    const files = draftAttachmentsRef.current.get(id) ?? []
    const whole =
      saved?.text === (draftTextsRef.current.get(id) ?? '') &&
      files.every(
        ({ attachmentId }) =>
          attachmentId && saved.attachmentIds?.includes(attachmentId),
      )
    if (whole) releaseMessage(id)
  }, [])
  /** The stash lets go of a prompt only once all of it is saved here, and no
      other save is on its way that could take it away again. */
  const settleStashed = useCallback((id: string) => {
    if (pendingDraftRef.current?.id === id || sentDraftsRef.current.has(id))
      return
    const saved = lastSavedDraftRef.current.get(id)
    const files = draftAttachmentsRef.current.get(id) ?? []
    settleStashedIn(
      id,
      () =>
        saved?.text === (draftTextsRef.current.get(id) ?? '') &&
        files.every(
          ({ attachmentId }) =>
            attachmentId && saved.attachmentIds?.includes(attachmentId),
        ),
    )
  }, [])

  const flushDraft = useCallback(() => {
    if (draftTimerRef.current) {
      clearTimeout(draftTimerRef.current)
      draftTimerRef.current = null
    }
    const live = pendingDraftRef.current
    pendingDraftRef.current = null
    // Over a break it waits until it is clear what the session holds.
    if (!live || draftBreakRef.current?.holds(live.id)) return
    const pending = withKept(live)
    const chain = draftSaveChainRef.current
    // Only while none is on its way or lost: what it leaves there is not what
    // was saved last (sending empties the draft while its words are still on
    // their way).
    const isSaved = () =>
      !sentDraftsRef.current.has(pending.id) &&
      draftSaveIsRedundant(lastSavedDraftRef.current.get(pending.id), pending)
    if (!chain.has(pending.id) && isSaved()) {
      settleStashed(pending.id)
      return
    }
    const runs = draftSaveRunRef.current
    const run = runs.get(pending.id)
    /** What a break left behind says and saves nothing any more. */
    const isOver = () => runs.get(pending.id) !== run
    const tail = (chain.get(pending.id) ?? Promise.resolve())
      .then(async () => {
        // Over a break it must not go out before it is clear what the session
        // holds. The text is still here, and is saved with the answer to that.
        if (isOver() || draftBreakRef.current?.holds(pending.id)) return
        // Re-check under the chain: an earlier link may have saved this very
        // value already. The saved-marker moves only AFTER the RPC resolves —
        // a failed save stays eligible for retry on the next flush. A chat
        // whose session is not read is not saved: that would go over what is
        // there. All of it is saved once it is joined.
        if (isSaved() || draftSync.isUnread(pending.id)) return
        catchUpRef.current?.noteSaved(pending.id, pending.text)
        const refused = await draftSync.saveDraft(pending.id, pending, isOver)
        if (isOver()) return
        if (refused) storeAgainRef.current(pending.id, refused)
        else {
          const there = lastSavedDraftRef.current.get(pending.id)?.attachmentIds
          for (const chip of draftAttachmentsRef.current.get(pending.id) ?? [])
            if (chip.attachmentId && there?.includes(chip.attachmentId))
              storedAgainRef.current.delete(chip.id)
        }
        letGoSaved(pending.id)
      })
      .catch((err) => {
        // It may have landed all the same: nobody knows what is saved now
        // (`draft-sync`), so the next save goes, whatever it carries.
        if (import.meta.env.DEV) {
          console.warn('[conversations] set-draft failed', err)
        }
      })
      .finally(() => {
        if (chain.get(pending.id) !== tail) return
        chain.delete(pending.id)
        settleStashed(pending.id)
      })
    chain.set(pending.id, tail)
  }, [draftSync, letGoSaved, settleStashed, withKept])

  /** Queue one debounced save for a server-backed session. Text and list
      changes for the same session fold into one pending write: a keystroke
      keeps a pending list, and a list change keeps the pending text — the
      case that matters is the post-send clear, where `''` and `[]` arrive
      back to back and must land in ONE `set-draft` that empties both. */
  const queueDraftSave = useCallback(
    (id: string, patch: { text?: string; attachmentIds?: string[] }) => {
      const known = conversationsRef.current.find((c) => c.id === id)
      // It would replace the draft in the record, which nobody has seen yet.
      if (known?.announced) return
      keptDraftsRef.current.delete(id)
      // Also a file of theirs that is stored only now, its words long saved.
      draftSync.draftChanged(id)
      const pending = pendingDraftRef.current
      if (pending && pending.id !== id) flushDraft()
      const carried = pending?.id === id ? pending : undefined
      const text =
        patch.text ??
        carried?.text ??
        draftTextsRef.current.get(id) ??
        known?.draftText ??
        ''
      let attachmentIds = patch.attachmentIds ?? carried?.attachmentIds
      // The list's own save may have failed: the draft would go on naming a
      // picture that has given way.
      if (!attachmentIds && replacedCopiesRef.current.has(id)) {
        const live = draftAttachmentsRef.current.get(id) ?? []
        attachmentIds = replacedCopiesRef.current.named(id, live)
      }
      pendingDraftRef.current = {
        id,
        text,
        ...(attachmentIds !== undefined ? { attachmentIds } : {}),
      }
      if (draftTimerRef.current) clearTimeout(draftTimerRef.current)
      draftTimerRef.current = setTimeout(flushDraft, DRAFT_SAVE_DEBOUNCE_MS)
    },
    [draftSync, flushDraft],
  )

  // Picked after it was typed: typing alone never comes by here again.
  const pickedDrafts = conversations.filter(
    (c) => c.draft && c.seatedBy === 'picked',
  )
  const picks = JSON.stringify(
    pickedDrafts.map((c) => [
      c.id,
      c.harness,
      c.model,
      c.thinkingLevel,
      c.speed,
      c.modelOptions,
    ]),
  )
  // biome-ignore lint/correctness/useExhaustiveDependencies: `picks` says when one changed
  useEffect(() => {
    for (const c of pickedDrafts)
      keepPick(c, draftTextsRef.current.get(c.id) ?? c.draftText, false)
  }, [picks])
  queueDraftSaveRef.current = queueDraftSave

  const setDraftText = useCallback(
    (id: string, text: string) => {
      // Here and not only with the save: without sessions none is queued.
      draftSync.draftChanged(id)
      const conv = conversationsRef.current.find((c) => c.id === id)
      // Before this text is known: it compares what was there with it.
      const isChanged =
        text !== (draftTextsRef.current.get(id) ?? conv?.draftText ?? '')
      if (isChanged) catchUpRef.current?.beforeKey(id)
      // After it: a list read since is not what the composer shows.
      noteReadDraft(id)
      draftTextsRef.current.set(id, text)
      if (isChanged) noteWritten(id)
      // Local drafts have no session yet; their text lives in the ref map so
      // in-tab switches keep it, and in localStorage to outlive the browser.
      // Also right after it got one, until its record was handed over.
      if (conv) keepUnsentText(id, text)
      if (!isChatStarting(id)) keepReturned(id, { text })
      // After it was kept: a row says so when the browser has no room for it.
      publishLiveDraft(id, text)
      if (conv?.draft) {
        keepPick(conv, text, false)
        if (
          !gettingSessionRef.current.has(id) &&
          !draftAttachmentsRef.current.get(id)?.length
        )
          settleStashedIn(id, () =>
            loadUnsentChats().some(
              (chat) => chat.id === id && chat.text === text,
            ),
          )
      }
      if (!serverEnabled) return
      if (!conv) return
      // It has its session already when a save waits for it: this list learns
      // so with the next render only.
      if (conv.draft && pendingDraftRef.current?.id !== id) return
      // A composer also reports a draft it was only filled with. There is
      // nothing to save, but the stash waits for it: a prompt that came back
      // is reported once more when all of it is in the box.
      if (!isChanged && !savesDraft(id)) {
        if (!draftBreakRef.current?.holds(id) && !keptDraftsRef.current.has(id))
          settleStashed(id)
        return
      }
      queueDraftSave(id, { text })
    },
    [
      serverEnabled,
      draftSync,
      noteReadDraft,
      noteWritten,
      savesDraft,
      settleStashed,
      queueDraftSave,
      keepUnsentText,
    ],
  )

  const letGoOfDraft = useCallback(
    (id: string) => {
      draftTextsRef.current.set(id, '')
      noteWritten(id)
      letUnsentGo(id)
      saveDraftText(id, '', { keepEmpty: true })
    },
    [letUnsentGo, noteWritten],
  )
  // Words that were still in a chat when it got its session (typed while its
  // first message went out, or left by a send whose answer was lost).
  handToSessionRef.current = async (id, text, files) => {
    if (!serverEnabled) return
    noteWritten(id)
    if (text) {
      queueDraftSave(id, { text })
      flushDraft()
      await draftSaveChainRef.current.get(id)
      if (lastSavedDraftRef.current.get(id)?.text !== text)
        throw new Error('the draft was not saved')
    }
    if (hasUnstoredDraftAttachments(files)) {
      storeDraftAttachments(id)
      await draftUploadChainRef.current.get(id)
      const left = draftAttachmentsRef.current.get(id) ?? []
      if (hasUnstoredDraftAttachments(left))
        throw new Error('a file was not stored')
    }
    // The browser's own copy goes after this: the draft has to name them.
    const ids = draftAttachmentIds(draftAttachmentsRef.current.get(id) ?? files)
    if (ids.length === 0) return
    queueDraftSave(id, { attachmentIds: ids })
    flushDraft()
    await draftSaveChainRef.current.get(id)
    const saved = lastSavedDraftRef.current.get(id)?.attachmentIds
    if (!ids.every((one) => saved?.includes(one)))
      throw new Error('the draft does not name its files')
  }

  const getDraftText = useCallback((id: string): string | undefined => {
    const live = draftTextsRef.current.get(id)
    if (live !== undefined) return live || undefined
    return conversationsRef.current.find((c) => c.id === id)?.draftText
  }, [])

  /** The replaced copies go once the saved draft no longer names them. A save
      that failed keeps them for the next one. */
  const releaseReplacedCopies = useCallback(
    async (id: string) => {
      const free = () =>
        replacedCopiesRef.current.free(
          id,
          draftAttachmentsRef.current.get(id) ?? [],
        )
      if (free().length === 0) return
      flushDraft()
      await draftSaveChainRef.current.get(id)
      const saved = lastSavedDraftRef.current.get(id)?.attachmentIds
      if (!saved) return
      const copies = free().filter((copy) => !saved.includes(copy))
      replacedCopiesRef.current.forget(id, copies)
      await releaseStoredAttachments(id, copies)
    },
    [flushDraft],
  )

  /** Store every chip in the list that has bytes but no server id yet, one
      at a time and behind any upload already running for the session, then
      park the list. Runs off the composer's event, never awaited by it. */
  const storeDraftAttachments = useCallback(
    (id: string) => {
      const chain = draftUploadChainRef.current
      const tail = (chain.get(id) ?? Promise.resolve())
        .then(async () => {
          // A chip whose upload failed is left without an id — the send path
          // stores it then, as it always did — and is not retried in this
          // run, or a store that is down would loop on it forever.
          const failed = new Set<string>()
          for (;;) {
            // Re-read under the chain: the user may have removed the chip, or
            // an earlier link may have stored it, while this one waited.
            const chip = draftAttachmentsRef.current
              .get(id)
              ?.find((a) => a.file && !a.attachmentId && !failed.has(a.id))
            if (!chip) break
            const stored = await draftUploads.start(chip, () =>
              uploadAttachments(id, [chip]),
            )
            const uploaded = stored.uploaded[0]
            if (!uploaded) {
              failed.add(chip.id)
              draftUploads.failed(chip.id)
              const left = draftAttachmentsRef.current.patch(id, chip.id, {
                notInDraft: stored.failures[0]?.reason ?? 'it was not stored',
              })
              if (left)
                patchConversation(id, (c) => ({ ...c, draftAttachments: left }))
              if (import.meta.env.DEV) {
                console.warn(
                  '[conversations] draft attachment upload failed',
                  stored.failures,
                )
              }
              continue
            }
            const patched = draftAttachmentsRef.current.patch(id, chip.id, {
              attachmentId: uploaded.attachmentId,
              notInDraft: undefined,
              name: uploaded.name,
            })
            const unwanted = draftUploads.stored(chip.id, Boolean(patched))
            if (!patched) {
              // It went out with a message, which takes this copy.
              if (!unwanted) continue
              // Removed from the composer while its bytes were in flight:
              // nothing references the copy, so it goes straight back out.
              void deleteAttachment({
                session_id: id,
                attachment_id: uploaded.attachmentId,
              }).catch((err) => {
                if (import.meta.env.DEV) {
                  console.warn(
                    '[conversations] orphaned draft attachment delete failed',
                    err,
                  )
                }
              })
              continue
            }
            // The composer's own chips learn the id through the conversation
            // record (ChatView feeds it back as `syncedAttachments`), so a
            // send reuses the stored bytes instead of uploading them again.
            patchConversation(id, (c) => ({ ...c, draftAttachments: patched }))
            // A record still being handed over names the copy as well: after a
            // reload nobody could tell for sure whose it is.
            keepUnsentChips(id)
          }
          const live = draftAttachmentsRef.current.get(id)
          if (!live) return
          queueDraftSave(id, {
            attachmentIds: replacedCopiesRef.current.named(id, live),
          })
          await releaseReplacedCopies(id)
        })
        .finally(() => {
          if (chain.get(id) === tail) chain.delete(id)
        })
      chain.set(id, tail)
    },
    [
      patchConversation,
      queueDraftSave,
      draftUploads,
      keepUnsentChips,
      releaseReplacedCopies,
    ],
  )

  // Written or attached while the session was being made: it had nowhere to go
  // yet, and nothing else saves it. The message itself left the composer when
  // it was sent, so what is there now is the next one. `seed` is the text the
  // chat opened with, which counts until the composer changes it.
  saveNewDraftRef.current = (id, seed) => {
    const text = draftTextsRef.current.get(id) ?? seed
    if (text) queueDraftSave(id, { text })
    if (draftAttachmentsRef.current.get(id)?.length) storeDraftAttachments(id)
  }

  // Each is stored again from its bytes, once. Where that is not possible the
  // chip says that the draft goes without it.
  storeAgainRef.current = (id, attachmentIds) => {
    const store = draftAttachmentsRef.current
    const refused = (store.get(id) ?? []).filter(
      (a) => a.attachmentId && attachmentIds.includes(a.attachmentId),
    )
    if (refused.length === 0) return
    const again = refused.filter(
      (a) => a.file && !storedAgainRef.current.has(a.id),
    )
    for (const chip of refused) {
      // A retry must upload the bytes again, not reuse the refused copy.
      draftUploads.failed(chip.id)
      store.patch(id, chip.id, {
        attachmentId: undefined,
        lostAttachmentId: chip.attachmentId,
        notInDraft: again.includes(chip) ? undefined : FILE_REFUSED,
      })
    }
    const live = store.get(id) ?? []
    patchConversation(id, (c) => ({ ...c, draftAttachments: live }))
    for (const chip of again) storedAgainRef.current.add(chip.id)
    if (again.length > 0) storeDraftAttachments(id)
    else queueDraftSave(id, { attachmentIds: draftAttachmentIds(live) })
  }
  const setDraftAttachments = useCallback(
    (
      id: string,
      attachments: Attachment[],
      change: DraftAttachmentChange = { reason: 'attach' },
    ) => {
      const conv = conversationsRef.current.find((c) => c.id === id)
      if (change.reason === 'attach' || change.reason === 'remove')
        catchUpRef.current?.beforeKey(id)
      const previous =
        draftAttachmentsRef.current.get(id) ?? conv?.draftAttachments ?? []
      noteReadDraft(id)
      if (!draftAttachmentsRef.current.get(id))
        loadedDraftFilesRef.current.set(id, draftAttachmentIds(previous))
      const next = draftAttachmentsRef.current.set(id, attachments)
      if (!sameIds(idsOf(previous), idsOf(next))) noteWritten(id)
      draftUploads.changed(previous, next, change.reason)
      // The record mirrors the live list so ChatView can hand ids and bytes
      // learned later back to the composer, and so a not-yet-refreshed
      // sidebar row reads the same chips this tab shows.
      patchConversation(id, (c) => ({
        ...c,
        draftAttachments: next.length > 0 ? next : undefined,
      }))
      if (!serverEnabled) return
      // Local drafts have no session to store into; their chips wait in the
      // ref map and are uploaded by the first send, as before.
      if (!conv) return
      if (!isChatStarting(id)) keepReturned(id, { attachments: next })
      if (conv.draft) return
      // Hydration only put bytes behind chips the server already lists.
      if (change.reason === 'hydrate') return
      draftSync.draftChanged(id)
      // The copies go: the list saved last is no longer one the session can
      // have, also when an undo brings the same one back.
      if (
        removedStoredAttachmentIds(previous, next, change.reason).length > 0
      ) {
        const saved = lastSavedDraftRef.current.get(id)
        const sent = sentDraftsRef.current.get(id) ?? []
        if (saved) sentDraftsRef.current.set(id, [...sent, saved])
      }
      // A record that is still being handed over names them, too.
      keepUnsentChips(id)
      if (change.reason === 'replace') {
        replacedCopiesRef.current.replace(id, previous, next)
      } else {
        void releaseRemovedDraftAttachments(id, previous, next, change.reason)
      }
      // One that comes back by an undo is a new case, and stored again.
      for (const { id: chip } of previous)
        if (!next.some((a) => a.id === chip))
          storedAgainRef.current.delete(chip)
      if (hasUnstoredDraftAttachments(next)) {
        storeDraftAttachments(id)
        return
      }
      queueDraftSave(id, {
        attachmentIds: replacedCopiesRef.current.named(id, next),
      })
      void releaseReplacedCopies(id)
    },
    [
      serverEnabled,
      draftSync,
      noteReadDraft,
      noteWritten,
      patchConversation,
      storeDraftAttachments,
      queueDraftSave,
      draftUploads,
      keepUnsentChips,
      releaseReplacedCopies,
    ],
  )

  // The files of the messages a reload stopped, once, behind their text. All
  // stay held until they are sent.
  // biome-ignore lint/correctness/useExhaustiveDependencies: once, on boot.
  useEffect(() => {
    // A chat from the engine isn't here yet: then the page opens on the first.
    const shown = (
      conversationsRef.current.find((c) => c.id === loadActiveId()) ??
      conversationsRef.current[0]
    )?.id
    void forgetOldFiles().catch(() => undefined)
    for (const { chatId, text, returned } of heldMessages()) {
      const chat = conversationsRef.current.find((c) => c.id === chatId)
      const now = chat?.draftText ?? text
      // Also when its session turns out to exist, with an empty draft.
      draftTextsRef.current.set(chatId, now)
      returnMessage(chatId, { text: now })
      void heldFiles(chatId).then((found) => {
        if (found.length > 0) {
          setDraftAttachments(chatId, found)
          flushSync(() => refillComposers(chatId))
        } else if (!now) releaseMessage(chatId)
      })
      // Not again on every reload.
      if (!returned && chatId !== shown) noticeInterrupted(chatId, text)
    }
  }, [])

  // The choices of a held message follow its chat. Once that has a session
  // after all (it was stopped, or the page reloaded, while the engine made
  // it), the session keeps the message as its draft.
  useEffect(() => {
    if (!conversations.some((c) => isMessageHeld(c.id))) return
    for (const { chatId, returned } of heldMessages()) {
      const chat = conversations.find((c) => c.id === chatId)
      if (!chat || !returned || isChatStarting(chatId)) continue
      if (chat.draft) {
        keepReturned(chatId, { chat })
        continue
      }
      const text = draftTextsRef.current.get(chatId)
      noteWritten(chatId)
      if (text) queueDraftSave(chatId, { text })
      if (draftAttachmentsRef.current.get(chatId)?.length)
        storeDraftAttachments(chatId)
      holdOn(chatId)
    }
  }, [conversations, noteWritten, queueDraftSave, storeDraftAttachments])
  /** Empty a started chat's composer; what is returned undoes it. */
  const emptyComposer = useCallback(
    (id: string) => {
      const chat = conversationsRef.current.find((c) => c.id === id)
      if (!chat || chat.draft) return null
      const held = () => ({
        text: getDraftText(id) ?? '',
        files:
          draftAttachmentsRef.current.get(id) ??
          conversationsRef.current.find((c) => c.id === id)?.draftAttachments ??
          [],
      })
      const { text, files } = held()
      if (!text.trim() && files.length === 0) return null
      const fill = (words: string, chips: Attachment[]) => {
        setDraftText(id, words)
        // As an edit: a removal would delete the stored files at once.
        setDraftAttachments(id, chips, { reason: 'edit' })
        // It may be open beside this list.
        replaceLiveDraft(id, words)
      }
      const isEmpty = () => {
        const now = held()
        return !now.text.trim() && now.files.length === 0
      }
      const release = () => {
        if (serverEnabled)
          void releaseRemovedDraftAttachments(id, files, held().files, 'remove')
      }
      fill('', [])
      return {
        replacement: null,
        undo: () => {
          if (isEmpty()) return fill(text, files)
          // Something was written there since: it stays, after what comes back.
          const now = held()
          const back = [{ id, text, attachments: files }]
          fill(
            draftWithPulledBack(now.text, back),
            filesWithPulledBack(now.files, back),
          )
        },
        commit: release,
      }
    },
    [serverEnabled, getDraftText, setDraftText, setDraftAttachments],
  )
  const discardUnsent = useCallback(
    (id: string) => discardDraft(id) ?? emptyComposer(id),
    [discardDraft, emptyComposer],
  )

  const getDraftAttachments = useCallback(
    (id: string): Attachment[] | undefined => {
      // A recorded empty list is a real answer (the chips went out on a
      // send); only an unknown conversation falls back to the boot snapshot.
      const live = draftAttachmentsRef.current.get(id)
      if (live !== undefined) return live.length > 0 ? live : undefined
      return conversationsRef.current.find((c) => c.id === id)?.draftAttachments
    },
    [],
  )

  catchUpRef.current = useDraftCatchUp({
    enabled: serverEnabled === true && connectionState === 'connected',
    watched: serverWatchedIds,
    conversationsRef,
    draftTextsRef,
    draftAttachmentsRef,
    writtenHereRef,
    keptDraftsRef,
    lastSavedDraftRef,
    // Let the read after a break reconcile the draft before looking again.
    isSaving: (id) => draftBreakRef.current?.holds(id) || savesDraft(id),
    setConversations,
    save: queueDraftSave,
    follow: followServerDraft,
  })

  // Text that was on its way when its chat left the screen (dictation).
  useEffect(
    () =>
      connectStoredDrafts({
        text: (id) =>
          conversationsRef.current.some((c) => c.id === id)
            ? (getDraftText(id) ?? '')
            : null,
        // A message that was put back keeps its files where they stood in it.
        places: (id) => {
          const placed = (getDraftAttachments(id) ?? []).flatMap((file) =>
            file.offset === undefined
              ? []
              : [[file.id, file.offset] as [string, number]],
          )
          return placed.length > 0 ? new Map(placed) : undefined
        },
        write: (id, text, places) => {
          setDraftText(id, text)
          const files = getDraftAttachments(id)
          if (!places || !files) return
          const moved = files.map((file) => ({
            ...file,
            offset: places.get(file.id) ?? file.offset,
          }))
          setDraftAttachments(id, moved, { reason: 'hydrate' })
        },
      }),
    [getDraftText, getDraftAttachments, setDraftText, setDraftAttachments],
  )
  /* The record of a chat that was only announced is there: the draft it was
     created with goes ahead of what was typed meanwhile, which is saved now. */
  const announcedRef = useRef<ReadonlySet<string>>(new Set())
  useEffect(() => {
    const before = announcedRef.current
    announcedRef.current = new Set(
      conversations.filter((c) => c.announced).map((c) => c.id),
    )
    for (const { id, announced, draftText } of conversations) {
      if (announced || !before.has(id)) continue
      const typed = draftTextsRef.current.get(id)
      if (typed !== undefined)
        setDraftText(id, [draftText, typed].filter(Boolean).join('\n\n'))
      const files = draftAttachmentsRef.current.get(id)
      if (files) setDraftAttachments(id, files)
      // Outside the effect, but at once: a key pressed before the composer is
      // replaced would save the old one's text over the draft.
      if (draftText) queueMicrotask(() => flushSync(() => refillComposers(id)))
    }
  }, [conversations, setDraftText, setDraftAttachments])
  draftBreakRef.current = useDraftAfterBreak({
    connected: serverEnabled ? connectionState === 'connected' : undefined,
    open: () => watchCountsRef.current.keys(),
    touched: () => [
      ...draftTextsRef.current.keys(),
      ...draftAttachmentsRef.current.keys(),
    ],
    held: (id) => {
      const chat = conversationsRef.current.find((c) => c.id === id)
      if (!chat || chat.draft) return undefined
      return {
        text: draftTextsRef.current.get(id) ?? chat.draftText ?? '',
        attachments:
          draftAttachmentsRef.current.get(id) ?? chat.draftAttachments ?? [],
      }
    },
    written: (id) => {
      const text = draftTextsRef.current.get(id)
      const attachments = draftAttachmentsRef.current.get(id)
      return {
        ...(text === undefined ? {} : { text }),
        ...(attachments ? { attachments } : {}),
      }
    },
    // An entry with several rows numbers them behind its own id.
    entries: (id) =>
      (conversationsRef.current.find((c) => c.id === id)?.messages ?? []).map(
        (message) => message.id.replace(/:\d+$/, ''),
      ),
    confirmed: confirmedDraft,
    attempts: (id) =>
      (sentDraftsRef.current.get(id) ?? []).map((draft) => ({
        text: draft.text,
        files: draft.attachmentIds ?? confirmedDraft(id).files,
      })),
    idle: async (id) => {
      await draftUploadChainRef.current.get(id)
      await draftSaveChainRef.current.get(id)
    },
    newest: async (id, options) => {
      const { items, page } = await fetchHydrationPage(id, options)
      return { items, hasMore: page.hasMore }
    },
    kept: (id) => keptDraftsRef.current.get(id),
    settle: (id, draft, confirmed, { isOwn, isKept, showsAnother }) => {
      if (isKept)
        keptDraftsRef.current.set(
          id,
          writtenHereRef.current.has(id) ? 'own' : 'copy',
        )
      else keptDraftsRef.current.delete(id)
      // An old save that never ends must not hold up the next one, and what
      // waits behind it must not go out over it.
      draftSaveChainRef.current.delete(id)
      draftSaveRunRef.current.set(id, Symbol(id))
      sentDraftsRef.current.delete(id)
      unsavedDraftsRef.current.delete(id)
      if (pendingDraftRef.current?.id === id) pendingDraftRef.current = null
      const texts = draftTextsRef.current
      const lists = draftAttachmentsRef.current
      const hasText = isOwn || texts.has(id)
      const hasList = isOwn || lists.get(id) !== undefined
      // A chat nobody wrote in here goes on following the session.
      if (hasText || hasList)
        lastSavedDraftRef.current.set(id, {
          text: confirmed.text,
          attachmentIds: [...confirmed.files],
        })
      else lastSavedDraftRef.current.delete(id)
      draftSync.readElsewhere(id)
      catchUpRef.current?.refilled(id, confirmed)
      // Theirs was taken in place of what was written here.
      if (!isOwn && showsAnother) writtenHereRef.current.delete(id)
      if (hasText) texts.set(id, draft.text)
      if (hasList) {
        lists.delete(id)
        lists.set(id, draft.attachments)
      }
      // At once: a key pressed before the composer is replaced would save the
      // old one's text over this.
      flushSync(() => {
        patchConversation(id, (c) => ({
          ...c,
          draftText: draft.text || undefined,
          draftAttachments:
            draft.attachments.length > 0 ? draft.attachments : undefined,
        }))
        if (showsAnother) {
          publishLiveDraft(id, hasText ? draft.text : undefined)
          draftReplaced(id)
        }
      })
    },
    save: async (id) => {
      queueDraftSave(id, {
        text: draftTextsRef.current.get(id) ?? '',
        attachmentIds: draftAttachmentIds(
          draftAttachmentsRef.current.get(id) ?? [],
        ),
      })
      flushDraft()
      await draftSaveChainRef.current.get(id)
    },
  })
  const flushCurrentDraft = useCallback(
    (id: string) => {
      const chips = draftAttachmentsRef.current.get(id)
      if (chips && hasUnstoredDraftAttachments(chips)) storeDraftAttachments(id)
      queueDraftSave(id, {
        text: draftTextsRef.current.get(id),
        attachmentIds: chips && draftAttachmentIds(chips),
      })
      flushDraft()
    },
    [storeDraftAttachments, queueDraftSave, flushDraft],
  )
  saveDraftNowRef.current = flushCurrentDraft

  const saveDrafts = useCallback(
    async (chat?: string) => {
      if (chat !== undefined && !serverEnabledRef.current)
        throw new Error('the sessions are away.')
      const uploads = draftUploadChainRef.current
      const saves = draftSaveChainRef.current
      const running = (chains: Map<string, Promise<void>>) =>
        [...chains].flatMap(([id, chain]) =>
          chat === undefined || id === chat ? [chain] : [],
        )
      const chats = () =>
        conversationsRef.current.filter(
          ({ id }) => chat === undefined || id === chat,
        )
      do {
        await Promise.allSettled(running(uploads))
        for (const { id, title } of chats()) {
          const files = draftAttachmentsRef.current.get(id) ?? []
          const why = fileInTheWay(title || 'New chat', files)
          if (why) throw new Error(why)
        }
        flushDraft()
        await Promise.all(running(saves))
        // What failed before gets one more try, now that it counts.
        for (const id of draftSync.unsavedChats()) {
          if (chat !== undefined && id !== chat) continue
          await draftSync.lookFirst(id)
          flushCurrentDraft(id)
        }
        await Promise.all(running(saves))
        // One of a chat deleted meanwhile has nowhere to go.
        if (chats().some((c) => unsavedDraftsRef.current.has(c.id)))
          throw new Error('your draft could not be saved.')
        // Again for whatever was written meanwhile.
      } while (
        running(uploads).length > 0 ||
        running(saves).length > 0 ||
        (pendingDraftRef.current &&
          (chat === undefined || pendingDraftRef.current.id === chat))
      )
    },
    [draftSync, flushDraft, flushCurrentDraft],
  )

  const saveDraftNow = useCallback(
    async (
      id: string,
      next?: { text: string; attachments: Attachment[] },
      onWords?: () => void,
    ) => {
      const conv = conversationsRef.current.find((c) => c.id === id)
      // An unsent chat's words and files are kept in this browser.
      if (!serverEnabled || !conv || conv.draft) return true
      const save = async () => {
        const text = getDraftText(id) ?? ''
        const live = getDraftAttachments(id) ?? []
        // This tab's own from here on: a session read would bring `next` back
        // as the draft, before the composer has it.
        draftTextsRef.current.set(id, text)
        draftAttachmentsRef.current.set(id, live)
        const files = next?.attachments ?? live
        const draft = {
          text: next ? next.text : text,
          attachmentIds: draftAttachmentIds(files),
        }
        queueDraftSave(id, draft)
        flushDraft()
        await draftSaveChainRef.current.get(id)
        const saved = lastSavedDraftRef.current.get(id)
        return {
          saved: draftSaveIsRedundant(saved, withKept({ id, ...draft })),
          whole: !hasUnstoredDraftAttachments(files),
        }
      }
      let result = await save()
      if (result.saved) onWords?.()
      // What there is has gone, and a file follows once it is stored. Not for
      // `next`: it is out of date by then.
      if (!next && !result.whole) {
        if (!draftUploadChainRef.current.has(id)) storeDraftAttachments(id)
        await draftUploadChainRef.current.get(id)?.catch(() => {})
        result = await save()
      }
      return result.saved && result.whole
    },
    [
      serverEnabled,
      queueDraftSave,
      flushDraft,
      getDraftText,
      getDraftAttachments,
      withKept,
      storeDraftAttachments,
    ],
  )

  const keepUntilSent = useCallback(
    (id: string, message: { text: string; attachments: Attachment[] }) => {
      const kept = { id: 'kept', ...message }
      const others = () =>
        (keptRef.current.get(id) ?? []).filter((other) => other !== kept)
      keptRef.current.set(id, [...others(), kept])
      void saveDraftNow(id)
      return () => {
        keptRef.current.set(id, others())
        void saveDraftNow(id)
      }
    },
    [saveDraftNow],
  )

  /* A hidden tab may be a refresh in progress — save what is not yet, so
     the debounce window doesn't swallow the last keystrokes. A window that
     loses the focus may lose it to another one with the same chat. */
  useEffect(() => {
    if (!serverEnabled || typeof document === 'undefined') return
    const saveAll = () => {
      flushDraft()
      draftSync.retryDrafts()
    }
    const onVisibilityChange = () => {
      if (document.visibilityState === 'hidden') saveAll()
    }
    document.addEventListener('visibilitychange', onVisibilityChange)
    window.addEventListener('blur', saveAll)
    return () => {
      document.removeEventListener('visibilitychange', onVisibilityChange)
      window.removeEventListener('blur', saveAll)
    }
  }, [serverEnabled, flushDraft, draftSync])
  // The sessions are there, or there again: what waited for them goes on.
  useEffect(() => {
    if (!serverEnabled || connectionState !== 'connected') return
    draftSync.retryDrafts()
    return draftSync.stopRetries
  }, [serverEnabled, connectionState, draftSync])

  return {
    conversations: placedConversations,
    conversationRecords: placedRecords,
    archivedConversations: placedArchive,
    settling,
    snoozing,
    grouping,
    pinning,
    reading,
    draftGroups,
    activeId,
    active: placedActive,
    connectionState,
    conversationsLoading,
    conversationsError,
    conversationLoadErrors: {
      ...conversationLoadErrors,
      ...transcriptSubscriptionErrors,
    },
    retryConversations,
    olderConversations,
    missingConversationIds,
    createNew,
    discardDraft: discardUnsent,
    beginFirstSend,
    endFirstSend,
    restoreDraft,
    addDraft,
    hasConversation,
    select,
    watchConversation,
    rename,
    saveDetails,
    setClaudeAccount,
    moveToProject,
    moveChatsToProject,
    remove,
    setModel,
    setThinkingLevel,
    setSpeed,
    setModelOptions,
    setMemoryBank,
    setSessionMetadata,
    setSystemPrompt,
    setAgentProfile,
    setSkills,
    setHarness,
    seatNewChat,
    setWorkingDir,
    prefillWorkingDir,
    chooseNoProject,
    appendMessage,
    updateMessage,
    settleUnsentMessage,
    compactConversation,
    loadOlderMessages,
    loadActivityEntries,
    ensureSession,
    setDraftText,
    letGoOfDraft,
    startArrived,
    saveDraftNow,
    keepUntilSent,
    getDraftText,
    setDraftAttachments,
    takeDraftUploads: draftUploads.take,
    getDraftAttachments,
    saveDrafts,
    connectDrafts: draftSync.connectDrafts,
    heardDraft: draftSync.heardDraft,
    readDraft: draftSync.readDraft,
    leaveDrafts: draftSync.leaveDrafts,
  }
}

export { uid }
