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
import { errText } from '@/lib/errors'
import { holdMessage, releaseMessage } from '@/lib/held-message'
import {
  type BackgroundDeps,
  type BackgroundStart,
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

/**
 * Sends `message` to every one of `choices`, each in a chat and a worktree of
 * its own. `chat` stays the unsent one it is, free for the next question. If
 * the worktrees can't be made none starts, and message and choices are back in
 * it; one chat that is refused later is a draft with the message, and the
 * others go on. Null when none was made.
 */
export async function askSeveral(
  message: ComposerSubmitPayload,
  chat: Conversation,
  choices: readonly ModelChoice[],
  takesProfiles: (harness: string) => boolean,
  deps: BackgroundDeps,
): Promise<BackgroundStart[] | null> {
  const title = message.text
  const of = choices.length
  setSeveralModels(chat.id, null)
  // Making worktrees takes a while. A reload finds the message in this one
  // until the chats hold it themselves; `chat` may hold the next by then.
  const keeper = draftLike(chat)
  holdMessage(keeper, message.text, message.attachments)
  noticeBackgroundStart({ chatId: chat.id, title, several: { of } })
  let starts: BackgroundStart[]
  try {
    starts = await startInBackground(
      message,
      chatsFor(chat, choices, takesProfiles),
      { ...deps, onPlaced: () => releaseMessage(keeper.id) },
    )
  } catch (err) {
    releaseMessage(keeper.id)
    if (!severalModels(chat.id)) setSeveralModels(chat.id, choices)
    giveBack(message, chat.id, deps)
    noticeBackgroundStart({
      chatId: chat.id,
      title,
      reason: `${errText(err)}. Several models at once need a git repository, for a worktree each`,
    })
    return null
  }
  dismissBackgroundNotice(chat.id)
  const started = starts.filter(({ state }) => state === 'started')
  if (started.length > 0)
    noticeBackgroundStart({
      chatId: started[0].chatId,
      title,
      several: { of, started: started.length },
    })
  starts.forEach(({ chatId, reason, unsure }, at) => {
    if (reason !== undefined)
      noticeBackgroundStart({
        chatId,
        title,
        reason: `${modelNameFromId(choices[at].model)}: ${reason}`,
        unsure,
      })
  })
  return starts
}
