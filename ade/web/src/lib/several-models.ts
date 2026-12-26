/**
 * One question to several models: which ones an unsent chat asks. Like T3
 * Code's, it is kept beside the chat for as long as the page is open, so
 * another chat in between doesn't lose it.
 */
import { useSyncExternalStore } from 'react'
import type { ComposerSubmitPayload } from '@/components/chat/composer/host'
import type { ProviderOptionSelection } from '@/components/chat/model-picker/lib/types'
import { modelNameFromId } from '@/components/chat/model-picker-presentation'
import {
  dismissBackgroundNotice,
  noticeBackgroundStart,
} from '@/lib/background-notices'
import { copyAgentOptions } from '@/lib/copy-agent-options'
import { errText } from '@/lib/errors'
import { holdMessage, releaseMessage } from '@/lib/held-message'
import {
  type BackgroundDeps,
  draftLike,
  giveBack,
  startInBackground,
} from '@/lib/start-in-background'
import type {
  Conversation,
  ModelId,
  SpeedLevel,
  ThinkingLevel,
} from '@/types/chat'

export interface ModelChoice {
  harness: string
  model: ModelId
  thinkingLevel: ThinkingLevel
  speed?: SpeedLevel
  modelOptions?: ProviderOptionSelection[]
}

const chosen = new Map<string, readonly ModelChoice[]>()
const listeners = new Set<() => void>()

/** Two or more; null while the chat asks its own model only. */
export function severalModels(chatId: string): readonly ModelChoice[] | null {
  return chosen.get(chatId) ?? null
}

export function setSeveralModels(
  chatId: string,
  next: readonly ModelChoice[] | null,
): void {
  if (next && next.length > 1) chosen.set(chatId, next)
  else if (!chosen.delete(chatId)) return
  for (const listener of listeners) listener()
}

export function useSeveralModels(
  chatId: string,
): readonly ModelChoice[] | null {
  const read = () => severalModels(chatId)
  return useSyncExternalStore(subscribe, read, read)
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

const same = (a: ModelChoice, b: ModelChoice) =>
  a.harness === b.harness && a.model === b.model

/** Adds the model, or takes it out if it is among them. */
export function toggleModel(
  now: readonly ModelChoice[],
  choice: ModelChoice,
): readonly ModelChoice[] {
  return now.some((one) => same(one, choice))
    ? now.filter((one) => !same(one, choice))
    : [...now, choice]
}

/** One unsent chat per model, with everything else that was chosen in `chat`. */
export function chatsFor(
  chat: Conversation,
  choices: readonly ModelChoice[],
  /** Whether a harness starts a chat from an agent profile. */
  takesProfiles: (harness: string) => boolean,
): Conversation[] {
  return choices.map(({ harness, ...choice }) =>
    draftLike(chat, {
      ...choice,
      // Named also when absent: another model's must not come along.
      speed: choice.speed,
      modelOptions: choice.modelOptions,
      harness,
      ...(takesProfiles(harness) ? {} : { agentProfile: undefined }),
    }),
  )
}

/** The chat's own model goes with what is chosen in the chat now. */
export function withOwn(
  choices: readonly ModelChoice[],
  own: ModelChoice,
): readonly ModelChoice[] {
  return choices.map((choice) => (same(choice, own) ? own : choice))
}

/** Why no worktrees can be made for the folder the person sees. */
function noWorktrees(chat: Conversation): string | null {
  if (chat.noProject)
    return 'this chat belongs to no project, so there is no git repository for them'
  if (chat.keepFolder)
    return 'this chat keeps the folder it was opened in. Pick the project’s own folder first'
  return null
}

/**
 * Sends `message` to every one of `choices`, each in a chat and a worktree of
 * its own. `chat` stays the unsent one it is, free for the next question. If
 * the worktrees can't be made none starts, and message and choices are back in
 * it; one chat that is refused later is a draft with the message, and the
 * others go on.
 */
export async function askSeveral(
  message: ComposerSubmitPayload,
  chat: Conversation,
  choices: readonly ModelChoice[],
  takesProfiles: (harness: string) => boolean,
  deps: BackgroundDeps,
): Promise<void> {
  const title = message.text
  const of = choices.length
  setSeveralModels(chat.id, null)
  // Making worktrees takes a while. A reload finds the message in this one
  // until the chats hold it themselves; `chat` may hold the next by then.
  const keeper = draftLike(chat)
  // Two questions in a row are two notices.
  const notice = { key: keeper.id, chatId: chat.id, title }
  holdMessage(keeper, message.text, message.attachments)
  noticeBackgroundStart({ ...notice, several: { of } })
  try {
    const why = noWorktrees(chat)
    if (why) throw new Error(why)
    const chats = chatsFor(chat, choices, takesProfiles)
    await copyAgentOptions(
      chat,
      chats.filter(
        (one) => one.harness === chat.harness && deps.keepsOptions(one),
      ),
    )
    const starts = await startInBackground(message, chats, {
      ...deps,
      onPlaced: () => {
        releaseMessage(keeper.id)
        dismissBackgroundNotice(keeper.id)
      },
      onStart: (start, at) => {
        const { chatId, reason, unsure } = start
        if (reason !== undefined)
          noticeBackgroundStart({
            chatId,
            title,
            reason: `${modelNameFromId(choices[at].model)}: ${reason}`,
            unsure,
          })
        deps.onStart?.(start, at)
      },
    })
    const started = starts.filter(({ state }) => state === 'started')
    if (started.length > 0)
      noticeBackgroundStart({
        ...notice,
        chatId: started[0].chatId,
        several: { of, started: started.length },
      })
  } catch (err) {
    releaseMessage(keeper.id)
    if (!severalModels(chat.id)) setSeveralModels(chat.id, choices)
    giveBack(message, chat.id, deps)
    const reason = errText(err)
    noticeBackgroundStart({
      ...notice,
      reason: reason.includes('no git repository')
        ? `${reason}. Several models at once get a git worktree each`
        : reason,
    })
  }
}
