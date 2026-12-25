/**
 * What a new chat starts on (`new_chats` in the harness's chat settings and in
 * a project's record): a model with its options, in one of the harnesses. The
 * harness keeps it, so it counts on every device and for chats a schedule, an
 * agent or the terminal starts. T3 Code's default and fallback model.
 */
import {
  type ChosenOptions,
  chosenOptions,
  speedOf,
} from '@/components/chat/model-picker/lib/iii-models'
import type { ProviderOptionSelection } from '@/components/chat/model-picker/lib/types'
import { getIiiClient } from '@/lib/iii-client'
import {
  DEFAULT_SPEED,
  DEFAULT_THINKING_LEVEL,
  type ModelId,
  type ModelOption,
  SPEED_FAST,
} from '@/types/chat'

/** A model of one harness and what was chosen for it; none named is its own. */
export interface ModelSelection {
  harness: string
  /** `provider::id`. */
  model: ModelId
  options?: ProviderOptionSelection[]
}

export interface NewChats {
  /** Null is automatic: the model that was used last. */
  default: ModelSelection | null
  /** Stands in while the default's provider is out of usage. */
  fallback: ModelSelection | null
}

export type ProjectNewChats =
  | { mode: 'inherit' }
  | { mode: 'set'; default: ModelSelection }

const record = (raw: unknown): Record<string, unknown> | null =>
  raw && typeof raw === 'object' && !Array.isArray(raw)
    ? (raw as Record<string, unknown>)
    : null

export function parseModelSelection(raw: unknown): ModelSelection | null {
  const row = record(raw)
  if (typeof row?.harness !== 'string' || !row.harness) return null
  if (typeof row.model !== 'string' || !row.model) return null
  const options = (Array.isArray(row.options) ? row.options : []).flatMap(
    (one): ProviderOptionSelection[] => {
      const option = record(one)
      return typeof option?.id === 'string' &&
        (typeof option.value === 'string' || typeof option.value === 'boolean')
        ? [{ id: option.id, value: option.value }]
        : []
    },
  )
  return {
    harness: row.harness,
    model: row.model,
    ...(options.length > 0 ? { options } : {}),
  }
}

/** Null on a harness from before it: then nothing of this shows. */
export function parseNewChats(settings: unknown): NewChats | null {
  const row = record(record(settings)?.new_chats)
  return row
    ? {
        default: parseModelSelection(row.default),
        fallback: parseModelSelection(row.fallback),
      }
    : null
}

/** One it can't read follows the global setting, like one that isn't there. */
export function parseProjectNewChats(raw: unknown): ProjectNewChats {
  const row = record(raw)
  const own = row?.mode === 'set' ? parseModelSelection(row.default) : null
  return own ? { mode: 'set', default: own } : { mode: 'inherit' }
}

/** The options as a chat keeps them: effort and speed in fields of their own. */
export function chatFields(
  options: ReadonlyArray<ProviderOptionSelection> = [],
): Required<ChosenOptions> {
  const find = (id: string) => options.find((one) => one.id === id)
  const effort = find('effort')?.value
  const speed = find('fastMode') ?? find('serviceTier')
  return {
    thinkingLevel: typeof effort === 'string' ? effort : DEFAULT_THINKING_LEVEL,
    speed: speed ? speedOf(speed) : DEFAULT_SPEED,
    // Fast stays in the list too: some agents have it as an option like others.
    modelOptions: options.filter(({ id }) => id !== 'effort'),
  }
}

/** The same model at the effort an agent profile names. */
export const atEffort = (
  selection: ModelSelection,
  effort: string,
): ModelSelection => ({
  ...selection,
  options: [
    { id: 'effort', value: effort },
    ...(selection.options ?? []).filter(({ id }) => id !== 'effort'),
  ],
})

/** What was picked, as it is stored. */
export function toSelection(
  harness: string,
  option: ModelOption,
  chosen: ChosenOptions,
): ModelSelection {
  const options = chosenOptions(option, chosen).filter(
    // The normal speed says nothing: the model runs at it anyway.
    ({ id, value }) =>
      !(id === 'fastMode' && value === false && chosen.speed !== SPEED_FAST),
  )
  return {
    harness,
    model: option.id,
    ...(options.length > 0 ? { options } : {}),
  }
}

export const NEW_CHAT_MODEL_FN = 'harness::new-chat-model'

/** Why the fallback stands in for the default, in the words of the notice. */
export interface OutOfUsage {
  /** The default, for the way back to it. */
  selection: ModelSelection
  /** Its name, the fallback's, and whose usage is up. */
  name: string
  using: string
  provider: string
  resetsAt: number | null
}

/** What a new chat starts on now. */
export interface NewChatStart {
  selection: ModelSelection
  outOfUsage?: OutOfUsage
}

function parseOutOfUsage(raw: unknown): OutOfUsage | null {
  const row = record(raw)
  const selection = parseModelSelection(row?.selection)
  if (!row || !selection) return null
  const text = (value: unknown) => (typeof value === 'string' ? value : '')
  return {
    selection,
    name: text(row.name) || selection.model,
    using: text(row.using),
    provider: text(row.provider),
    resetsAt: typeof row.resets_at_ms === 'number' ? row.resets_at_ms : null,
  }
}

export function parseNewChatStart(raw: unknown): NewChatStart | null {
  const row = record(raw)
  const selection = parseModelSelection(row?.selection)
  if (!selection) return null
  const outOfUsage = parseOutOfUsage(row?.out_of_usage)
  return { selection, ...(outOfUsage ? { outOfUsage } : {}) }
}

/**
 * The options of the default that count only in chats a person starts, by id:
 * a schedule or an agent gets the model's own instead.
 */
export async function readPersonOnly(): Promise<string[]> {
  const client = await getIiiClient()
  const ids = record(await client.call(NEW_CHAT_MODEL_FN, {}))?.person_only
  return Array.isArray(ids) ? ids.filter((id) => typeof id === 'string') : []
}

/**
 * What runs on a plan someone signed in with (`runs` of
 * `harness::accounts::list`): a provider for iii's own loop, else a harness.
 */
export async function readPlans(): Promise<string[]> {
  const client = await getIiiClient()
  const families = record(
    await client.call('harness::accounts::list', {}),
  )?.harnesses
  if (!Array.isArray(families)) throw new Error('no accounts')
  return families.flatMap((family) => {
    const runs = record(family)?.runs
    return Array.isArray(runs)
      ? runs.filter((id): id is string => typeof id === 'string')
      : []
  })
}

/** Null when nothing is set, or nothing of it can run. */
export async function readNewChatStart(input: {
  projectId?: string
  root?: string
  /** Its permission level decides whether the fallback may be another harness's. */
  sessionId?: string
}): Promise<NewChatStart | null> {
  const client = await getIiiClient()
  return parseNewChatStart(
    await client.call(NEW_CHAT_MODEL_FN, {
      ...(input.projectId ? { project_id: input.projectId } : {}),
      ...(input.root ? { root: input.root } : {}),
      ...(input.sessionId ? { session_id: input.sessionId } : {}),
    }),
  )
}
