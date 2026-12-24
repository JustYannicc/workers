/**
 * What the model picker lists: one tab for the favorites, one per harness,
 * and a search over all of them. Pure: the panel draws these rows.
 */
import type { HarnessEntry } from '@/lib/harnesses'
import { searchModels } from '@/lib/model-search'
import {
  discoveryBlocksModels,
  type ProviderListEntry,
} from '@/lib/models-catalog'
import { listedIn, type PinnedModel } from '@/lib/pinned-models'
import type { ModelId, ModelOption, ThinkingLevel } from '@/types/chat'
import {
  AUTOMATIC_ROW,
  automaticMatches,
  buildProviderGroups,
  filterWordsOf,
  type ModelPickerAutomatic,
  type ProviderGroup,
  providerDisplayName,
  providerGroupState,
} from '../model-picker-catalog'
import {
  formatModelLabel,
  providerForModel,
} from '../model-picker-presentation'
import type { HarnessChoice } from './types'

/** The rail's first tab; harness ids never start with a colon. */
export const FAVORITES_TAB = ':favorites'

/** A harness with the models it offers. */
export interface HarnessList {
  harness: HarnessEntry
  options: readonly ModelOption[]
  providers: readonly ProviderListEntry[]
}

export interface ModelRowData {
  kind: 'model'
  key: string
  harness: HarnessEntry
  option: ModelOption
  provider: ProviderListEntry | undefined
  /** The effort it applies; undefined leaves the picker's own memory. */
  effort?: ThinkingLevel
}

/** Rows the arrows walk and Enter takes; the others only stand between them. */
export type WalkableRow = Extract<
  PickerRow,
  { kind: 'model' | 'automatic' | 'older' }
>

export const isWalkable = (row: PickerRow): row is WalkableRow =>
  row.kind === 'model' || row.kind === 'automatic' || row.kind === 'older'

export type PickerRow =
  | ModelRowData
  /** Stores no model: the worker resolves one itself. */
  | { kind: 'automatic'; key: string; label: string }
  | { kind: 'provider'; key: string; group: ProviderGroup; configured: boolean }
  /** A provider to set up, or one that says why it has no models. */
  | { kind: 'setup'; key: string; group: ProviderGroup; note: string | null }
  /** What xAI's discovery found out: credits, a refused key. */
  | { kind: 'notice'; key: string; group: ProviderGroup }
  | { kind: 'older'; key: string; count: number; open: boolean }

/** The Automatic row leads every tab, and a search that its label matches. */
export function automaticRow(
  automatic: ModelPickerAutomatic | undefined,
  query: string,
): PickerRow[] {
  return automaticMatches(automatic, filterWordsOf(query))
    ? [{ kind: 'automatic', key: AUTOMATIC_ROW, label: automatic.label }]
    : []
}

const rowKey = (list: string, harness: string, id: ModelId) =>
  `${list}/${harness}/${id}`

/** The entry behind a model's row in a harness, with or without its star. */
export const favoriteEntry = (
  favorites: readonly PinnedModel[],
  harness: string,
  id: ModelId,
) => listedIn(favorites, harness).find((entry) => entry.id === id)

export const isFavorite = (
  favorites: readonly PinnedModel[],
  harness: string,
  id: ModelId,
) => {
  const entry = favoriteEntry(favorites, harness, id)
  return entry !== undefined && !entry.off
}

function modelRow(
  list: string,
  { harness, providers }: HarnessList,
  option: ModelOption,
): ModelRowData {
  const providerId = providerForModel(option.id)
  return {
    kind: 'model',
    key: rowKey(list, harness.id, option.id),
    harness,
    option,
    provider: providers.find((provider) => provider.id === providerId),
  }
}

/**
 * The favorites in the person's order. One from before favorites had a
 * harness belongs to the chat's harness when that offers the model, else to
 * the first that does.
 */
export function favoriteRows(
  favorites: readonly PinnedModel[],
  lists: readonly HarnessList[],
  current: string,
): ModelRowData[] {
  const ordered = [
    ...lists.filter((list) => list.harness.id === current),
    ...lists.filter((list) => list.harness.id !== current),
  ]
  const seen = new Set<string>()
  return favorites.flatMap((favorite) => {
    for (const list of ordered) {
      if (
        favorite.off ||
        (favorite.harness ?? list.harness.id) !== list.harness.id
      )
        continue
      const option = list.options.find(({ id }) => id === favorite.id)
      if (!option) continue
      const row = modelRow('favorite', list, option)
      if (seen.has(row.key)) return []
      seen.add(row.key)
      return [{ ...row, effort: favorite.effort }]
    }
    return []
  })
}

/** One harness's models under their providers, the older ones folded away last. */
export function harnessRows(
  list: HarnessList,
  {
    modelless = new Set(),
    configurable = false,
    olderOpen = false,
    keep,
  }: {
    /** Configured providers that list no model at all. */
    modelless?: ReadonlySet<string>
    /** Providers can be set up from here: list those that need it. */
    configurable?: boolean
    olderOpen?: boolean
    /** An older model that stays in sight: the chat's own, or a favorite. */
    keep?: (id: ModelId) => boolean
  } = {},
): PickerRow[] {
  const folded = (option: ModelOption) =>
    option.older === true && !keep?.(option.id)
  const groups = buildProviderGroups({
    options: list.options.filter((option) => !folded(option)),
    providers: configurable
      ? list.providers
      : list.providers.filter((provider) => provider.discovery),
    modelless,
  })
  const older = list.options.filter(folded)
  const rows = groups.flatMap((group): PickerRow[] => {
    const provider = list.providers.find(({ id }) => id === group.label)
    const state = providerGroupState(group, provider)
    const header: PickerRow = {
      kind: 'provider',
      key: `provider/${group.label}`,
      group,
      configured: configurable && (state.configured || state.catalogIsUsable),
    }
    const notice: PickerRow[] =
      group.label === 'xai' && provider?.discovery
        ? [{ kind: 'notice', key: `notice/${group.label}`, group }]
        : []
    if (state.catalogIsUsable || (!configurable && state.hasModels)) {
      return [
        // One provider needs no heading of its own.
        ...(configurable || groups.length > 1 ? [header] : []),
        ...notice,
        ...group.options.map((option) => modelRow('list', list, option)),
      ]
    }
    const note = !state.configured
      ? null
      : state.unavailable
        ? 'Provider not loaded.'
        : (provider?.credential_error ??
          'No models with this key. Configure to check it.')
    if (!configurable || (notice.length > 0 && state.configured))
      return [header, ...notice]
    return [
      header,
      ...notice,
      { kind: 'setup', key: `setup/${group.label}`, group, note },
    ]
  })
  if (older.length === 0) return rows
  return [
    ...rows,
    { kind: 'older', key: 'older', count: older.length, open: olderOpen },
    ...(olderOpen ? older.map((option) => modelRow('list', list, option)) : []),
  ]
}

/**
 * Every harness's models that match, best first; a favorite and the chat's
 * harness break ties. A provider that needs setting up has no models to pick:
 * its matches are one row that leads there.
 */
export function searchRows(
  query: string,
  lists: readonly HarnessList[],
  favorites: readonly PinnedModel[],
  current: string,
  configurable = false,
): PickerRow[] {
  const rows = [
    ...lists.filter((list) => list.harness.id === current),
    ...lists.filter((list) => list.harness.id !== current),
  ].flatMap((list) =>
    list.options.map((option) => modelRow('search', list, option)),
  )
  const found = searchModels(rows, query, (row) => {
    const providerId = providerForModel(row.option.id) ?? ''
    return {
      texts: [
        formatModelLabel(row.option.label),
        row.option.id,
        providerDisplayName(row.provider, providerId),
        row.harness.name,
      ],
      favorite: isFavorite(favorites, row.harness.id, row.option.id),
    }
  })
  if (!configurable) return found
  const setups = new Set<string>()
  return found.flatMap((row): PickerRow[] => {
    const label = providerForModel(row.option.id) ?? '—'
    const group = { label, options: [row.option] }
    if (
      row.harness.id !== current ||
      providerGroupState(group, row.provider).catalogIsUsable
    )
      return [row]
    if (setups.has(label)) return []
    setups.add(label)
    return [{ kind: 'setup', key: `setup/${label}`, group, note: null }]
  })
}

/** Why the chat can't take the row's model now; null when it can. */
export function whyNot(
  { harness, provider }: ModelRowData,
  current: string,
  choice: HarnessChoice | undefined,
): string | null {
  if (provider) {
    const name = providerDisplayName(provider, provider.id)
    if (discoveryBlocksModels(provider)) return `${name} refuses this key.`
    if (provider.available === false) return `${name} is not running.`
    // One that signs in by itself has no key to name.
    if (provider.configured === false && provider.credential_env_var)
      return `${name} has to be set up first.`
  }
  if (harness.id === current) return null
  return choice ? choice.reasonFor(harness) : null
}

/** One model of a harness under two providers: the only time they are named. */
export const fromTwoProviders = (
  row: ModelRowData,
  rows: readonly ModelRowData[],
) =>
  rows.some(
    (other) =>
      other !== row &&
      other.harness.id === row.harness.id &&
      formatModelLabel(other.option.label) ===
        formatModelLabel(row.option.label),
  )

export const isHeading = (row: PickerRow) => row.kind === 'provider'

/** Its name typed in the search brings up xAI's notice, as its tab does. */
export function xaiNotice(
  query: string,
  own: HarnessList | undefined,
): PickerRow[] {
  const found = own?.providers.some(
    ({ id, discovery }) => id === 'xai' && discovery !== undefined,
  )
  if (!found || !'xai'.includes(query.trim().toLowerCase())) return []
  const group = { label: 'xai', options: [] }
  return [{ kind: 'notice', key: 'notice/xai', group }]
}

/**
 * What the rows on screen mean for this chat, before anything is clicked: why
 * the harness (`list`, a tab's) can't be used, or that a pick in another one
 * hands the chat over. The favorites and a search show several harnesses.
 */
export function noteOf(
  list: HarnessList | undefined,
  rows: readonly ModelRowData[],
  current: string,
  locked: boolean,
  choice: HarnessChoice | undefined,
): string | null {
  if (!choice) return null
  const why = (harness: HarnessEntry) => {
    const reason =
      harness.state !== 'ready' || (!locked && harness.id !== current)
        ? choice.reasonFor(harness)
        : null
    return reason && `${harness.name}: ${reason}`
  }
  if (list) {
    const reason = why(list.harness)
    if (reason) return reason
  }
  if (locked) return null
  if (list)
    return list.harness.id === current ? null : choice.noteFor(list.harness)
  const others = rows.some(
    ({ harness }) =>
      harness.id !== current && choice.reasonFor(harness) === null,
  )
  return others ? choice.noteFor(null) : null
}

/** Why a harness lists no model. */
export function emptyList(
  { harness }: HarnessList,
  state: 'loading' | 'ready' | 'failed',
  canAdd: boolean,
): string {
  if (!harness.capabilities.model)
    return `${harness.name} chooses its own model.`
  if (state === 'loading') return 'Loading models…'
  if (state === 'failed')
    return `${harness.name} did not answer. Its models show once it does.`
  return canAdd ? 'No models yet. Add a provider to get some.' : 'No models.'
}
