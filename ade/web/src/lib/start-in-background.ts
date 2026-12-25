/**
 * Starts new chats from one message without a view of them: the composer's
 * "Start in background", and one question to several models at once.
 *
 * What was written is never lost. A chat that does not start keeps the words
 * and the files as its draft, with the reason. Only when no chat was touched
 * does this throw, and then the message is still the caller's.
 */

import { optionChanges } from '@/components/chat/agent-options/use-agent-options'
import type { ComposerSubmitPayload } from '@/components/chat/composer/host'
import {
  turnEffort,
  turnModelOptions,
} from '@/components/chat/model-picker/lib/turn-options'
import { effectiveSpeed, speedOptionsFor } from '@/components/chat/speed'
import {
  agentIdForSend,
  DEFAULT_SYSTEM_PROMPT_STATE,
  selectionForSend,
  skillSelectionForSend,
} from '@/components/chat/system-prompt-selection'
import {
  type ConversationsApi,
  deriveTitle,
  emptyConversation,
} from '@/hooks/use-conversations'
import { expandAttachments } from '@/lib/attachments'
import {
  hasStorableAttachments,
  linkStoredAttachments,
  uploadAttachments,
} from '@/lib/attachments/store'
import { loadApprovalGateDefaults } from '@/lib/backend/approval-gate-config'
import {
  addAlwaysAllow,
  getApprovalSettings,
  type PermissionMode,
  setApprovalMode,
} from '@/lib/backend/approval-settings'
import type { ChatBackend, ChatStreamOptions } from '@/lib/backend/types'
import {
  beginChatStart,
  type ChatStart,
  chatStarted,
  keepChatStart,
  startChatsTogether,
  startNewChat,
} from '@/lib/chat-start'
import { errText } from '@/lib/errors'
import { expandFileMentions, parseFileMentions } from '@/lib/file-mentions'
import { holdMessage, holdOn, releaseMessage } from '@/lib/held-message'
import { newMessageId } from '@/lib/session-id'
import { setUpWorktree } from '@/lib/setup-script'
import { expandSlashInvocations } from '@/lib/slash-commands'
import {
  type Conversation,
  DEFAULT_SPEED,
  DEFAULT_THINKING_LEVEL,
  type ModelOption,
} from '@/types/chat'

export interface BackgroundStart {
  chatId: string
  /** `draft`: it did not start; the words and files are its draft. */
  state: 'started' | 'draft'
  reason?: string
  /** What the person should know although it started (a file not read). */
  notices: string[]
}

export interface BackgroundDeps {
  chats: Pick<
    ConversationsApi,
    | 'addDraft'
    | 'ensureSession'
    | 'getDraftText'
    | 'setDraftText'
    | 'getDraftAttachments'
    | 'setDraftAttachments'
  >
  /** `harness::send` without following the answer. */
  send: NonNullable<ChatBackend['queueMessage']>
  /** The chat's model; undefined when nothing offers it any more. */
  modelOf: (
    chat: Conversation,
  ) => ModelOption | undefined | Promise<ModelOption | undefined>
  /** The harness a send names; undefined on an engine without the catalogue. */
  harnessOf: (chat: Conversation) => string | undefined
  /** Its agent keeps the model's options itself (`options::set`): a turn that
      carries them is refused. */
  keepsOptions: (chat: Conversation) => boolean
  /** The mode the person sees; `stored` while it is still being read, which
      keeps the chat's own, else the engine's default. Null without a gate. */
  permissionMode: PermissionMode | 'stored' | null
}

/**
 * An unsent chat with the choices of `chat` and nothing that was written in
 * it. It is not in the list yet. A worktree is one chat's, so a chat that
 * works in one hands on neither that folder nor its project.
 */
export function draftLike(
  chat: Conversation,
  own: Partial<Conversation> = {},
): Conversation {
  const { noProject: _last, ...empty } = emptyConversation(
    chat.model,
    chat.thinkingLevel ?? DEFAULT_THINKING_LEVEL,
    undefined,
    chat.speed,
  )
  return {
    ...empty,
    harness: chat.harness,
    modelOptions: chat.modelOptions,
    agentProfile: chat.agentProfile,
    systemPrompt: chat.systemPrompt,
    skills: chat.skills,
    memoryBank: chat.memoryBank,
    // What workers' composer controls keep. A started chat's has its history.
    ...(chat.draft ? { sessionMetadata: chat.sessionMetadata } : {}),
    ...(chat.keepFolder
      ? {}
      : {
          workingDir: chat.workingDir,
          projectId: chat.projectId,
          noProject: chat.noProject,
        }),
    ...own,
  }
}

/**
 * `drafts` are unsent chats, each with its own choices; one that is not in the
 * list yet is added once it is sure to start or to keep the message. Several
 * get a worktree each from one commit, or none starts. The answers come in the
 * order of `drafts`.
 */
export async function startInBackground(
  message: ComposerSubmitPayload,
  drafts: readonly Conversation[],
  deps: BackgroundDeps,
): Promise<BackgroundStart[]> {
  const places =
    drafts.length > 1 ? await startChatsTogether(drafts[0], drafts.length) : []
  return Promise.all(
    drafts.map((draft, at) => startOne(message, draft, places[at], deps)),
  )
}

async function startOne(
  message: ComposerSubmitPayload,
  draft: Conversation,
  place: ChatStart | undefined,
  deps: BackgroundDeps,
): Promise<BackgroundStart> {
  const { id } = draft
  const notices: string[] = []
  deps.chats.addDraft({
    ...draft,
    ...(draft.titleManual ? {} : { title: deriveTitle(message.text) }),
  })
  const begun = beginChatStart(id)
  // Its first message is on the way already; this one must not replace it.
  if (!begun) {
    giveBack(message, id, deps)
    return {
      chatId: id,
      state: 'draft',
      reason: 'this chat is starting already',
      notices,
    }
  }
  const stopped = begun.stopped.then((): never => {
    throw new Error('stopped before it was sent')
  })
  // Every wait ends when somebody stops the chat.
  const orStop = <T>(work: Promise<T>): Promise<T> =>
    Promise.race([work, stopped])
  stopped.catch(() => undefined)
  let hasSession = false
  let waits = true
  const settle = () => {
    if (!waits) return
    waits = false
    releaseMessage(id)
    begun.end()
  }

  try {
    holdMessage(draft, message.text, message.attachments)
    const harness = deps.harnessOf(draft)
    const model = await orStop(offeredModel(draft, deps))
    await orStop(Promise.resolve(optionChanges(id, harness)))

    const start = place ?? (await orStop(startNewChat(draft)))
    if (start?.notice) notices.push(start.notice)
    const folder = start?.folder ?? draft.workingDir ?? null
    await orStop(
      deps.chats.ensureSession(
        id,
        message.text,
        start?.folder
          ? {
              workingDir: start.folder,
              ...(start.worktree ? { keepFolder: true } : {}),
              ...(start.projectId ? { projectId: start.projectId } : {}),
            }
          : undefined,
      ),
    )
    hasSession = true
    chatStarted(id)
    holdOn(id)
    if (start?.worktree) await orStop(setUpWorktree(id, start.worktree))

    const options: ChatStreamOptions = {
      ...choicesForSend(draft, model, deps.keepsOptions(draft)),
      ...(await orStop(readMessage(message, id, folder, model, notices))),
      ...(harness ? { harness } : {}),
      sessionId: id,
      messageId: newMessageId(),
      workingDir: folder,
      approvalGateAvailable: deps.permissionMode !== null,
    }
    if (deps.permissionMode) await orStop(permit(id, deps.permissionMode))
    // From here on Stop is the harness's, as in any chat.
    settle()
    await sendOnce(message, model.id, options, deps.send)
    return { chatId: id, state: 'started', notices }
  } catch (err) {
    // Made for this chat, and nothing has run in it: its next try gets it.
    if (place && !hasSession) keepChatStart(draft, place)
    giveBack(message, id, deps)
    return { chatId: id, state: 'draft', reason: errText(err), notices }
  } finally {
    settle()
  }
}

/** Never another model without a word: the person picked this one. */
async function offeredModel(
  draft: Conversation,
  { modelOf }: BackgroundDeps,
): Promise<ModelOption> {
  if (!draft.model) throw new Error('select a model before sending')
  const model = await modelOf(draft)
  if (!model)
    throw new Error("this model isn't available any more. Pick another one")
  return model
}

/**
 * A chat gets its mode and the engine's allowed functions when it is first
 * opened, and this one may never have been. Throws when they can't be set: no
 * message runs in a mode other than the one the person sees.
 */
async function permit(
  id: string,
  seen: PermissionMode | 'stored',
): Promise<void> {
  const settings = await getApprovalSettings(id)
  if (settings.mode_set_at === 0) {
    const { allowlist, defaultMode } = await loadApprovalGateDefaults()
    for (const functionId of allowlist) await addAlwaysAllow(id, functionId)
    await setApprovalMode(id, seen === 'stored' ? defaultMode : seen)
  } else if (seen !== 'stored' && seen !== settings.mode) {
    await setApprovalMode(id, seen)
  }
}

function choicesForSend(
  draft: Conversation,
  model: ModelOption,
  agentKeepsOptions: boolean,
): ChatStreamOptions {
  const first = { turnEstablished: false, willQueue: false }
  const prompt = draft.systemPrompt ?? DEFAULT_SYSTEM_PROMPT_STATE
  // A profile brings its own prompt and skills; the harness refuses both.
  const agent = draft.agentProfile?.id ?? agentIdForSend(prompt, first)
  const thinkingLevel = draft.thinkingLevel ?? DEFAULT_THINKING_LEVEL
  const modelOptions = agentKeepsOptions
    ? undefined
    : turnModelOptions(model, {
        modelOptions: draft.modelOptions,
        thinkingLevel,
        speed: draft.speed ?? DEFAULT_SPEED,
        agentProfile: draft.agentProfile,
      })
  return {
    thinkingLevel: turnEffort(model, thinkingLevel),
    ...(modelOptions ? { modelOptions } : {}),
    ...(speedOptionsFor(model).length > 0
      ? { speed: effectiveSpeed(model, draft.speed) }
      : {}),
    ...(agent
      ? { agent }
      : {
          systemPrompt: selectionForSend(prompt, false),
          skills: skillSelectionForSend(draft.skills, first),
        }),
  }
}

/** What the message carries beside its words. A part that can't be read is a
    notice, never a stopped send, as in an open chat. */
async function readMessage(
  message: ComposerSubmitPayload,
  sessionId: string,
  folder: string | null,
  model: ModelOption,
  notices: string[],
): Promise<
  Pick<ChatStreamOptions, 'attachedBlocks' | 'attachedImages' | 'attachedFiles'>
> {
  const blocks: string[] = []
  const mentions = folder ? parseFileMentions(message.text) : []
  if (folder && mentions.length > 0) {
    const read = await expandFileMentions(folder, mentions)
    blocks.push(...read.blocks)
    for (const { path, reason } of read.failures)
      notices.push(`could not attach ${path}: ${reason}`)
  }

  const files: Pick<ChatStreamOptions, 'attachedImages' | 'attachedFiles'> = {}
  if (hasStorableAttachments(message.attachments)) {
    // Each chat stores its own copy: a file belongs to one session.
    const stored = await uploadAttachments(sessionId, message.attachments)
    const read = await expandAttachments(
      linkStoredAttachments(message.attachments, stored.uploaded),
      { vision: model.supportsVision, model: model.id },
    )
    blocks.push(...read.blocks)
    if (stored.blocks.length > 0) files.attachedFiles = stored.blocks
    if (read.images.length > 0) files.attachedImages = read.images
    for (const { name, reason } of stored.failures)
      notices.push(`could not store ${name}: ${reason}`)
    for (const { name, reason } of read.failures)
      notices.push(`could not read ${name}: ${reason}`)
  }

  for (const skill of await expandSlashInvocations(message.text.trim())) {
    if (skill.status === 'attached') blocks.push(skill.block)
    else notices.push(`could not attach ${skill.command}`)
  }
  return { ...files, ...(blocks.length > 0 ? { attachedBlocks: blocks } : {}) }
}

/** An answer can get lost although the message arrived. The repeat has the
    same key, so the harness takes the message once. */
async function sendOnce(
  message: ComposerSubmitPayload,
  model: string,
  options: ChatStreamOptions,
  send: BackgroundDeps['send'],
): Promise<void> {
  const words = message.text || '(attachments only)'
  try {
    await send(words, model, options)
  } catch {
    await send(words, model, options)
  }
}

/** Below what was typed in the chat meanwhile. */
function giveBack(
  message: ComposerSubmitPayload,
  id: string,
  { chats }: BackgroundDeps,
): void {
  const typed = chats.getDraftText(id)
  chats.setDraftText(
    id,
    [typed, message.text].filter((text) => text?.trim()).join('\n\n'),
  )
  if (message.attachments.length === 0) return
  chats.setDraftAttachments(id, [
    ...(chats.getDraftAttachments(id) ?? []),
    ...message.attachments,
  ])
}
