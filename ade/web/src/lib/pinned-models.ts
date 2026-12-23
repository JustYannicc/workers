/**
 * The person's favorite models.
 *
 * A favorite is a harness plus a model: the same model runs differently
 * through iii's own loop and through another agent, so starring it in one
 * says nothing about the other. This module is the list: what is stored, the
 * part of it one picker shows, the pure edits (star, unstar, move, effort),
 * and the hook that reads it. Nothing here touches the catalog itself.
 *
 * iii's first favorite is what a new chat starts on until the person has
 * started one, after which new chats follow their last chat's model (see
 * `loadLastModel` in `lib/storage`).
 */

import { useSyncExternalStore } from 'react'
import { DEFAULT_HARNESS_ID } from '@/lib/harnesses'
import type { ModelId, ModelOption, ThinkingLevel } from '@/types/chat'

export interface PinnedModel {
  id: ModelId
  /** The effort the favorite applies when picked; `default` leaves the model's own. */
  effort: ThinkingLevel
  /**
   * The harness it was starred in. Absent on favorites kept from before they
   * had one: those belong to every harness that offers the model.
   */
  harness?: string
}

const STORAGE_KEY = 'iii-chat-pinned-models'
const CHANGE_EVENT = 'iii-pinned-models-change'

function isPinnedModel(value: unknown): value is PinnedModel {
  if (!value || typeof value !== 'object') return false
  const row = value as Record<string, unknown>
  return (
    typeof row.id === 'string' &&
    row.id.length > 0 &&
    typeof row.effort === 'string' &&
    row.effort.length > 0 &&
    (row.harness === undefined || typeof row.harness === 'string')
  )
}

/** The stored list; empty until the person stars a model. */
export function loadPinnedModels(): PinnedModel[] {
  try {
    const parsed: unknown = JSON.parse(
      localStorage.getItem(STORAGE_KEY) ?? '[]',
    )
    return Array.isArray(parsed) ? dedupe(parsed.filter(isPinnedModel)) : []
  } catch {
    return []
  }
}

/** Store the list; every `usePinnedModels` re-reads. */
export function savePinnedModels(list: readonly PinnedModel[]): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(dedupe(list)))
  } catch {
    /* best-effort */
  }
  snapshot = undefined
  if (typeof window !== 'undefined') {
    window.dispatchEvent(new Event(CHANGE_EVENT))
  }
}

/** iii's first favorite: what a new chat starts on before there was one. */
export function pinnedDefaultModel(): PinnedModel | null {
  return (
    loadPinnedModels().find((entry) => inHarness(entry, DEFAULT_HARNESS_ID)) ??
    null
  )
}

// `useSyncExternalStore` wants a stable snapshot between changes, so the
// parsed list is cached until a save (or another tab's storage event).
let snapshot: PinnedModel[] | undefined
const NONE: PinnedModel[] = []

function readSnapshot(): PinnedModel[] {
  if (snapshot === undefined) snapshot = loadPinnedModels()
  return snapshot
}

function subscribe(onChange: () => void): () => void {
  const onStorage = (event: StorageEvent) => {
    if (event.key === null || event.key === STORAGE_KEY) {
      snapshot = undefined
      onChange()
    }
  }
  window.addEventListener(CHANGE_EVENT, onChange)
  window.addEventListener('storage', onStorage)
  return () => {
    window.removeEventListener(CHANGE_EVENT, onChange)
    window.removeEventListener('storage', onStorage)
  }
}

/** The stored list, live. */
export function usePinnedModels(): PinnedModel[] {
  return useSyncExternalStore(subscribe, readSnapshot, () => NONE)
}

function inHarness(entry: PinnedModel, harness: string): boolean {
  return entry.harness === undefined || entry.harness === harness
}

function dedupe(list: readonly PinnedModel[]): PinnedModel[] {
  const seen = new Set<string>()
  return list.filter((entry) => {
    const key = JSON.stringify([entry.harness, entry.id])
    if (seen.has(key)) return false
    seen.add(key)
    return true
  })
}

/** The favorites a picker shows: this harness's, of the models it offers now. */
export function pinnedModelsFor(
  stored: readonly PinnedModel[],
  harness: string,
  options: readonly ModelOption[],
): PinnedModel[] {
  const offered = new Set(options.map((option) => option.id))
  const seen = new Set<ModelId>()
  return stored.filter((entry) => {
    if (!inHarness(entry, harness) || !offered.has(entry.id)) return false
    if (seen.has(entry.id)) return false
    seen.add(entry.id)
    return true
  })
}

/**
 * The stored list after a picker changed the part it shows from `shown` to
 * `next`. Favorites it does not show (another harness's, a model whose
 * provider is away) keep their place.
 */
export function mergePinnedModels(
  stored: readonly PinnedModel[],
  shown: readonly PinnedModel[],
  next: readonly PinnedModel[],
): PinnedModel[] {
  const shownSet = new Set(shown)
  const queue = [...next]
  const merged = stored.flatMap((entry) => {
    if (!shownSet.has(entry)) return [entry]
    const replacement = queue.shift()
    return replacement ? [replacement] : []
  })
  return [...merged, ...queue]
}

/**
 * Star a model, at `at` or at the end. An already starred one moves rather
 * than doubling, and takes the effort given.
 */
export function pinModel(
  list: readonly PinnedModel[],
  entry: PinnedModel,
  at?: number,
): PinnedModel[] {
  const existing = list.find((pinned) => pinned.id === entry.id)
  const without = list.filter((pinned) => pinned.id !== entry.id)
  const next = existing ? { ...existing, effort: entry.effort } : entry
  const index =
    at === undefined
      ? without.length
      : Math.max(0, Math.min(at, without.length))
  return [...without.slice(0, index), next, ...without.slice(index)]
}

export function unpinModel(
  list: readonly PinnedModel[],
  id: ModelId,
): PinnedModel[] {
  return list.filter((pinned) => pinned.id !== id)
}

/** Move a favorite to `toIndex` (clamped); a model not starred is left alone. */
export function movePinnedModel(
  list: readonly PinnedModel[],
  id: ModelId,
  toIndex: number,
): PinnedModel[] {
  const entry = list.find((pinned) => pinned.id === id)
  return entry ? pinModel(list, entry, toIndex) : [...list]
}

/** The favorite's effort, for the model that is starred; others are untouched. */
export function withPinnedEffort(
  list: readonly PinnedModel[],
  id: ModelId,
  effort: ThinkingLevel,
): PinnedModel[] {
  return list.map((pinned) =>
    pinned.id === id && pinned.effort !== effort
      ? { ...pinned, effort }
      : pinned,
  )
}

export function isPinned(list: readonly PinnedModel[], id: ModelId): boolean {
  return list.some((pinned) => pinned.id === id)
}
