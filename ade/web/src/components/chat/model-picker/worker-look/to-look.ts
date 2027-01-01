import type { PieceAct } from '@/components/parts/pieces'
import { DEFAULT_HARNESS_ID, harnessStateLabel } from '@/lib/harnesses'
import type {
  ModelPickerHarness,
  ModelPickerOption,
  ModelPickerOptionKind,
  ModelPickerRow,
} from '@/types/injectable-ui'
import { levelsOf } from '../ComposerEffortColumn'
import type { ColumnControl } from '../effort-controls'
import {
  isProviderInstancePickerReady,
  type ProviderInstanceEntry,
} from '../lib/instances'
import { selectableProviderOptionChoices } from '../lib/model-options'
import { isReasoningControl } from '../lib/model-traits'
import type { ProviderOptionDescriptor } from '../lib/types'
import { describeUnavailableInstance } from '../looks/describe-unavailable'
import type { LevelRowProps } from '../looks/look'
import { getDisplayModelName } from '../providerIconUtils'
import { type TraitsSelection, ULTRATHINK_IN_BODY_NOTE } from '../traits'
import type { ModelRowProps, Picker } from '../use-picker'

const SPEED: ReadonlyArray<string> = ['serviceTier', 'fastMode']

/**
 * The kinds of options a worker's look may draw. An agent can list any option;
 * one of another kind is drawn by the console.
 */
export function optionKind(
  descriptor: ProviderOptionDescriptor,
): ModelPickerOptionKind | null {
  if (descriptor.role === 'mode') return null
  if (descriptor.id === 'thinking') return 'thinking'
  if (isReasoningControl(descriptor)) return 'level'
  if (descriptor.id === 'contextWindow') return 'context'
  return SPEED.includes(descriptor.id) ? 'speed' : null
}

/** The console's names for its rows aren't the look's: they hold a model's id. */
const names = new Map<string, string>()
export function shortId(key: string): string {
  const name = names.get(key) ?? `r${names.size + 1}`
  names.set(key, name)
  return name
}

export const pieceName = (
  ...parts: ['close' | 'manage'] | [string, string] | [string, string, string]
) => JSON.stringify(parts)

/** What stands behind a look's rows, by the id the look has for them. */
export type LogoOf =
  | { harness: ProviderInstanceEntry['harness'] }
  | { model: ModelRowProps['model'] }

export interface ForLook {
  harnesses: ModelPickerHarness[]
  rows: ModelPickerRow[]
  options: ModelPickerOption[]
  acts: Map<string, PieceAct>
  logos: Map<string, LogoOf>
  /** Options of the model the look doesn't get. */
  others: ColumnControl[]
}

/** With one value only there is nothing to choose. */
const hasChoice = (descriptor: ProviderOptionDescriptor) =>
  descriptor.type === 'boolean' ||
  selectableProviderOptionChoices(descriptor).length > 1

export const LOCKED = 'Nothing can be changed now'

/**
 * Why a harness can't be used, for the look: in the console's words alone. The
 * sentence of its worker can name an account or an address; it stands in
 * `Notices` and is read out on the piece.
 */
const stateInWords = ({ harness }: ProviderInstanceEntry): string =>
  harnessStateLabel(harness, DEFAULT_HARNESS_ID)

/** All a worker's look gets, and what its pieces do. */
export function toLook(
  picker: Picker,
  traits: TraitsSelection,
  {
    locked,
    onClose,
    onManage,
  }: {
    /** Nothing can be changed now. */
    locked: boolean
    onClose?: (() => void) | undefined
    onManage: () => void
  },
): ForLook {
  const acts: ForLook['acts'] = new Map()
  const logos: ForLook['logos'] = new Map()
  acts.set(pieceName('close'), {
    label: 'Close',
    group: 'close',
    act: () => onClose?.(),
  })
  acts.set(pieceName('manage'), {
    label: 'Manage models',
    group: 'manage',
    act: onManage,
  })

  const rail = picker.harnesses
  const harnesses = (rail?.instanceEntries ?? []).map((entry) => {
    const { instanceId: id, displayName: name } = entry
    const isReady = isProviderInstancePickerReady(entry)
    const isLocked = rail?.disabledInstanceIds.has(id) === true
    const reason = isLocked
      ? (rail?.reasonOf(entry) ?? LOCKED)
      : isReady
        ? null
        : (entry.snapshot.message ?? 'Not ready')
    const canOpen =
      !isLocked &&
      (isReady || rail?.selectableUnavailableInstanceIds.has(id) === true)
    const open = rail?.selectedInstanceId === id
    logos.set(id, { harness: entry.harness })
    acts.set(pieceName('harness', id), {
      label: isReady || isLocked ? name : describeUnavailableInstance(entry),
      group: 'harness',
      pressed: open,
      why: canOpen ? null : reason,
      act: () => rail?.onSelectInstance(id),
    })
    return {
      id,
      name,
      open,
      chosen: rail?.chosenInstanceId === id,
      ready: isReady,
      reason: isLocked ? LOCKED : isReady ? null : stateInWords(entry),
    }
  })

  const rows = picker.list.itemKeys.flatMap((key): ModelPickerRow[] => {
    const row = picker.rowOf(key)
    if (!row) return []
    const id = shortId(key)
    if (row.kind !== 'model') {
      const fold =
        row.kind === 'section'
          ? {
              label: row.section.name,
              open: row.section.isExpanded,
              count: row.section.count,
            }
          : row.kind === 'all'
            ? {
                label: row.isExpanded ? 'Show fewer' : 'Show all',
                open: row.isExpanded,
                count: row.count,
              }
            : { label: 'Older models', open: row.isExpanded, count: null }
      acts.set(pieceName('fold', id), {
        label: fold.label,
        group: 'model',
        expanded: fold.open,
        act: () => picker.activate(key),
      })
      return [{ kind: 'fold', id, ...fold }]
    }
    const { model } = row
    const name = getDisplayModelName(model)
    const provider = model.provider ?? null
    const reason =
      row.disabledReason ?? (model.isUnavailable ? 'Unavailable' : null)
    logos.set(id, { model })
    acts.set(pieceName('model', id), {
      label: [name, provider, model.entry.displayName]
        .filter(Boolean)
        .join(', '),
      group: 'model',
      row: id,
      pressed: row.isSelected,
      why: reason,
      act: () => picker.activate(key),
    })
    if (!model.isFixed)
      acts.set(pieceName('star', id), {
        label: `Star: ${name}`,
        group: 'star',
        row: id,
        aside: true,
        pressed: row.isFavorite,
        act: () => row.onToggleFavorite(model.instanceId, model.slug),
      })
    return [
      {
        kind: 'model',
        id,
        name,
        provider,
        harness: model.entry.displayName,
        chosen: row.isSelected,
        starred: model.isFixed ? null : row.isFavorite,
        startsAt: row.startsAt,
        isNew: model.badge === 'new',
        // Of one model alone it is its provider's state, in our words.
        reason: reason && picker.reasonForAll ? LOCKED : reason,
      },
    ]
  })

  const options: ModelPickerOption[] = []
  const others: ColumnControl[] = []
  const controls: ColumnControl[] = traits.modelIsUnavailable
    ? []
    : traits.descriptors.map((descriptor) =>
        descriptor.type === 'select'
          ? { kind: 'select', descriptor }
          : { kind: 'boolean', descriptor },
      )
  for (const control of controls) {
    const { descriptor } = control
    const kind = optionKind(descriptor)
    if (kind === null) {
      if (hasChoice(descriptor)) others.push(control)
      continue
    }
    const byWord =
      descriptor.id === traits.primarySelectDescriptor?.id &&
      traits.ultrathinkInBodyText
    const reason = locked
      ? (picker.reasonForAll ?? LOCKED)
      : byWord
        ? ULTRATHINK_IN_BODY_NOTE
        : null
    const values = levelsOf(control, traits, byWord)
    for (const value of values)
      acts.set(pieceName('option', descriptor.id, value.id), {
        label: spoken(descriptor.label, value),
        group: `option ${descriptor.id}`,
        pressed: value.selected,
        why: reason,
        act: value.onPick,
      })
    options.push({
      id: descriptor.id,
      kind,
      label: descriptor.label,
      // Not which word in the prompt sets it.
      reason: reason && LOCKED,
      values: values.map(({ id, label, description, note, ...value }) => ({
        id,
        label,
        hint: note ?? description ?? null,
        chosen: value.selected,
        isDefault: value.isDefault === true,
      })),
    })
  }
  return { harnesses, rows, options, acts, logos, others }
}

const spoken = (option: string, { label, note }: LevelRowProps) =>
  [`${option}: ${label}`, note].filter(Boolean).join('. ')

/** A speed that is no faster one, and so costs no more. */
const PLAIN_SPEED: ReadonlyArray<string> = ['default', 'standard']

/**
 * What is really set, in words: the level, a faster speed, and every other
 * option that isn't as the model has it by itself.
 */
export function optionsInWords(
  traits: TraitsSelection,
  /** The model's options as it lists them, before anything was chosen. */
  own: ReadonlyArray<ProviderOptionDescriptor> = [],
): string[] {
  return traits.descriptors.flatMap((descriptor) => {
    const { id, label } = descriptor
    const kind = optionKind(descriptor)
    if (descriptor.type === 'boolean') {
      const isOn = descriptor.currentValue === true
      const byItself = own.find((one) => one.id === id)?.currentValue === true
      if (isOn) return kind === 'speed' || !byItself ? [label] : []
      return byItself ? [`${label} off`] : []
    }
    const value = traits.selectValue(descriptor)
    const choice = descriptor.options.find((one) => one.id === value)
    if (!choice) return []
    if (kind === 'level') return [choice.label]
    if (kind === 'speed')
      return PLAIN_SPEED.includes(choice.id) ? [] : [choice.label]
    return choice.isDefault || choice.id === 'default'
      ? []
      : [`${label} ${choice.label}`]
  })
}
