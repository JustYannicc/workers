/**
 * iii's side of the picker: its harnesses and models in, a pick and the chosen
 * options out. The picker itself is T3 Code's and knows none of this.
 */
import { useRef } from 'react'
import { useHarnessModels } from '@/hooks/use-harness-models'
import { useConversationsCtxOptional } from '@/lib/conversations-context'
import {
  BUILT_IN_HARNESS,
  DEFAULT_HARNESS_ID,
  type HarnessEntry,
  harnessPickable,
} from '@/lib/harnesses'
import { useHiddenModels } from '@/lib/hidden-models'
import { requestModelLibrary } from '@/lib/model-library/open'
import type { ProviderListEntry } from '@/lib/models-catalog'
import {
  listedIn,
  rememberEffort,
  savePinnedModels,
  toggleStar,
  usePinnedModels,
} from '@/lib/pinned-models'
import { playUiSound } from '@/lib/ui-sounds'
import { GENERAL_ANCHOR } from '@/pages/Configuration/lib/general-settings-index'
import { openGeneralSettingsRow } from '@/pages/Configuration/lib/reveal-general-row'
import {
  DEFAULT_SPEED,
  type ModelId,
  type ModelOption,
  type SpeedLevel,
  type ThinkingLevel,
} from '@/types/chat'
import { ComposerEffortColumn } from './ComposerEffortColumn'
import { ComposerPickerFooter } from './ComposerPickerFooter'
import type { DockedModelPickerProps } from './DockedModelPicker'
import { describeComposerEffort } from './describeComposerEffort'
import {
  type ChosenFields,
  fieldsFromSelections,
  pickerModels,
  selectionsFromFields,
  storedInFields,
} from './lib/iii-models'
import { otherOptions } from './lib/iii-options'
import {
  AUTOMATIC_MODEL,
  OWN_MODEL,
  ownModelRow,
  providerLabel,
  providerReason,
} from './lib/iii-reasons'
import { providerInstanceEntry } from './lib/instances'
import type { ModelPick } from './lib/picker-props'
import type {
  ProviderOptionDescriptor,
  ProviderOptionSelection,
} from './lib/types'
import { PickerNote } from './PickerNote'
import type { HarnessChoice, ModelPickerAutomatic } from './types'

export interface PickerBridgeInput {
  value: ModelId | null
  options: ModelOption[]
  /** The harness `options` belong to: the chat's. */
  harness?: string
  /** Every harness, when the picker chooses one too. */
  choice?: HarnessChoice
  /** Providers declared to the router; defaults to the chat context's. */
  providers?: ProviderListEntry[]
  thinkingLevel: ThinkingLevel
  /** A host that asks first answers with a promise of whether it took it. */
  onChange: (next: ModelId, thinkingLevel?: ThinkingLevel) => unknown
  onThinkingLevelChange: (next: ThinkingLevel) => void
  speed?: SpeedLevel
  /** Absent hides the speed. */
  onSpeedChange?: (next: SpeedLevel) => void
  /** What was chosen beside effort and speed. */
  modelOptions?: ReadonlyArray<ProviderOptionSelection>
  /** Absent hides those options. */
  onModelOptionsChange?: (next: ProviderOptionSelection[]) => void
  showReasoningEffort?: boolean
  automatic?: ModelPickerAutomatic
  /** Why nothing can be changed here; the models can still be looked at. */
  lockedReason?: string | null
  /** A picked model is being checked: nothing else is taken meanwhile. */
  switching?: boolean
  /** Adding a provider and setting one up belong to this picker. */
  showProviderConfiguration?: boolean
  /** Where a provider is added, when not in the Providers dialog. */
  onAddProvider?: () => void
  loading?: boolean
}

const CHECKING = 'Checking whether this chat fits the model…'

/** The chat's harness; without a catalogue iii, or a bare entry for an agent. */
function ownEntry(
  harness: string,
  choice: HarnessChoice | undefined,
): HarnessEntry {
  return (
    choice?.entries.find(({ id }) => id === harness) ??
    (harness === DEFAULT_HARNESS_ID
      ? BUILT_IN_HARNESS
      : { ...BUILT_IN_HARNESS, id: harness, name: harness, worker: harness })
  )
}

export function usePickerBridge(
  input: PickerBridgeInput,
  { open, onClose }: { open: boolean; onClose: () => void },
): {
  picker: Omit<DockedModelPickerProps, 'modelLabel' | 'searchInputRef'>
  suffix: React.ReactNode
  detail: string | null
} {
  const {
    value,
    options,
    harness = DEFAULT_HARNESS_ID,
    choice,
    thinkingLevel,
    speed = DEFAULT_SPEED,
    showReasoningEffort = true,
    automatic,
    lockedReason = null,
    switching = false,
    showProviderConfiguration = true,
    loading = false,
  } = input
  const ctx = useConversationsCtxOptional()
  const stored = usePinnedModels()
  const hidden = useHiddenModels()
  const ownProviders = input.providers ?? ctx?.presentProviders ?? []
  const own = ownEntry(harness, choice)
  const entries = choice?.entries.some(({ id }) => id === harness)
    ? choice.entries
    : [own, ...(choice?.entries ?? [])]
  const readable = (entry: HarnessEntry) =>
    harnessPickable(entry) && entry.capabilities.model
  const modelsOf = useHarnessModels(
    open
      ? entries
          .filter((entry) => entry.id !== harness && readable(entry))
          .map(({ id }) => id)
      : [],
  )
  // Right after a pick in another harness the chat has not read its list yet;
  // the picker has, and goes on with it.
  const known = modelsOf(harness)
  const fresh = options.length === 0 && known.options.length > 0
  const reading = loading && !fresh
  const listOf = (entry: HarnessEntry) =>
    entry.id !== harness
      ? modelsOf(entry.id)
      : {
          options: fresh ? known.options : options,
          providers: fresh ? known.providers : ownProviders,
          state: reading ? ('loading' as const) : ('ready' as const),
        }

  const model = !own.capabilities.model
    ? OWN_MODEL
    : (value ?? (automatic ? AUTOMATIC_MODEL : ''))
  const instanceEntries = entries.map((entry) => {
    const list = listOf(entry)
    const isOwn = entry.id === harness
    const offered = list.options.filter(
      ({ id }) => !hidden[entry.id]?.includes(id) || (isOwn && id === value),
    )
    const models = !entry.capabilities.model
      ? [ownModelRow(entry)]
      : pickerModels(offered, {
          providerName: (id) => providerLabel(list.providers, id),
          ...(isOwn ? { current: value, loading: reading } : {}),
        })
    return providerInstanceEntry(
      entry,
      {
        state: entry.capabilities.model ? list.state : 'ready',
        models:
          isOwn && automatic
            ? [
                { slug: AUTOMATIC_MODEL, name: automatic.label, isFixed: true },
                ...models,
              ]
            : models,
        ...(isOwn &&
        entry.id === DEFAULT_HARNESS_ID &&
        !reading &&
        list.options.length === 0
          ? { notice: 'No models yet. Add a provider to get some.' }
          : list.options.length > 0 && offered.length === 0
            ? { notice: 'All its models are hidden in Settings.' }
            : {}),
      },
      DEFAULT_HARNESS_ID,
    )
  })
  const modelOptionsByInstance = new Map(
    instanceEntries.map((entry) => [entry.instanceId, entry.models]),
  )

  // The effort and speed each model was last at here, for the way back.
  const remembered = useRef(new Map<string, ChosenFields>())
  const memoryKey = (instanceId: string, id: ModelId) => `${instanceId}/${id}`
  const ownModels = modelOptionsByInstance.get(harness) ?? []
  // An agent's own mode has its pill beside the picker, and its own way there.
  const inFields = storedInFields(input.onSpeedChange !== undefined)
  const isOther = (descriptor: ProviderOptionDescriptor) =>
    input.onModelOptionsChange !== undefined &&
    descriptor.role !== 'mode' &&
    !storedInFields(true)(descriptor)
  const descriptorsOf = (instanceId: string, id: ModelId) =>
    (
      modelOptionsByInstance.get(instanceId)?.find((one) => one.slug === id)
        ?.capabilities?.optionDescriptors ?? []
    ).filter((descriptor) => inFields(descriptor) || isOther(descriptor))
  const traits = {
    instanceId: harness,
    model,
    models: ownModels.map((one) => ({
      ...one,
      capabilities: { optionDescriptors: descriptorsOf(harness, one.slug) },
    })),
    modelOptions: [
      ...selectionsFromFields(descriptorsOf(harness, model), {
        thinkingLevel,
        speed,
      }),
      ...(input.modelOptions ?? []),
    ],
    onModelOptionsChange: (
      next: Parameters<typeof fieldsFromSelections>[0],
    ) => {
      const fields = fieldsFromSelections(next)
      playUiSound('tick')
      if (value) {
        remembered.current.set(memoryKey(harness, value), fields)
        savePinnedModels(
          rememberEffort(stored, value, harness, fields.thinkingLevel),
        )
      }
      if (fields.thinkingLevel !== thinkingLevel)
        input.onThinkingLevelChange(fields.thinkingLevel)
      if (fields.speed !== speed) input.onSpeedChange?.(fields.speed)
      const others = otherOptions(
        descriptorsOf(harness, model).filter(isOther),
        input.modelOptions ?? [],
        next ?? [],
      )
      if (others) input.onModelOptionsChange?.(others)
    },
  }
  const { suffix, detail } =
    showReasoningEffort && value
      ? describeComposerEffort(traits, 'label', 'sm')
      : { suffix: null, detail: null }

  /** What a model starts at: where it was here, else what its favorite says. */
  const startOf = (instanceId: string, id: ModelId): ChosenFields => {
    const wanted = remembered.current.get(memoryKey(instanceId, id)) ?? {
      thinkingLevel:
        listedIn(stored, instanceId).find((one) => one.id === id && !one.off)
          ?.effort ?? 'default',
      speed,
    }
    return fieldsFromSelections(
      selectionsFromFields(descriptorsOf(instanceId, id), wanted),
    )
  }

  const pick = (instanceId: string, slug: string) => {
    playUiSound('switch')
    if (slug === AUTOMATIC_MODEL) {
      automatic?.onSelect()
      onClose()
      return
    }
    if (value)
      remembered.current.set(memoryKey(harness, value), {
        thinkingLevel,
        speed,
      })
    if (instanceId !== harness) {
      const entry = entries.find(({ id }) => id === instanceId)
      if (!entry || !choice) return
      const start = startOf(instanceId, slug)
      remembered.current.set(memoryKey(instanceId, slug), start)
      const id = slug === OWN_MODEL ? null : slug
      const { asks } = choice.onPick(entry, id, start.thinkingLevel)
      if (asks || id === null) onClose()
      return
    }
    // Its own model again: the chat's effort stands.
    if (slug === OWN_MODEL || slug === value) return
    const start = startOf(harness, slug)
    const result = input.onChange(slug, start.thinkingLevel)
    const apply = () => {
      if (start.thinkingLevel !== thinkingLevel)
        input.onThinkingLevelChange(start.thinkingLevel)
    }
    // A model switch in a started chat: the effort only once it is made. The
    // host asks or says why not, behind the picker.
    if (result instanceof Promise)
      void result.then(
        (accepted) => (accepted === true ? apply() : onClose()),
        onClose,
      )
    else apply()
  }

  const addProvider =
    input.onAddProvider ?? (() => requestModelLibrary({ view: 'add-provider' }))
  const canConfigure = showProviderConfiguration && ctx !== null
  const fixed = lockedReason !== null || switching || reading
  const note = switching
    ? CHECKING
    : lockedReason
      ? null
      : (choice?.noteFor(null) ?? null)

  return {
    suffix,
    detail,
    picker: {
      activeInstanceId: harness,
      model,
      instanceEntries,
      modelOptionsByInstance,
      loadingInstanceIds: new Set(
        entries
          .filter((entry) => readable(entry) || entry.id === harness)
          .filter((entry) => listOf(entry).state === 'loading')
          .map(({ id }) => id),
      ),
      favorites: entries.flatMap(({ id }): ModelPick[] =>
        listedIn(stored, id)
          .filter((entry) => !entry.off)
          .map((entry) => ({ instanceId: id, model: entry.id })),
      ),
      onToggleFavorite: (instanceId, slug) =>
        savePinnedModels(
          toggleStar(
            stored,
            slug,
            instanceId,
            instanceId === harness && slug === value
              ? thinkingLevel
              : startOf(instanceId, slug).thinkingLevel,
          ),
        ),
      // One that needs signing in says so itself, and can be opened for that.
      getInstanceDisabledReason: ({ instanceId, harness: entry }) =>
        instanceId === harness || !harnessPickable(entry)
          ? null
          : (choice?.reasonFor(entry) ?? null),
      getModelDisabledReason: (instanceId, slug) => {
        if (lockedReason) return lockedReason
        if (switching) return CHECKING
        const entry = entries.find(({ id }) => id === instanceId)
        return entry && slug !== AUTOMATIC_MODEL && slug !== OWN_MODEL
          ? providerReason(listOf(entry).providers, slug)
          : null
      },
      onInstanceModelChange: pick,
      ...(choice || canConfigure
        ? {
            onOpenProviderSetup: (instanceId: string) =>
              instanceId === DEFAULT_HARNESS_ID
                ? addProvider()
                : openGeneralSettingsRow([GENERAL_ANCHOR.harnesses]),
          }
        : {}),
      ...(canConfigure && harness === DEFAULT_HARNESS_ID
        ? { onAddProvider: addProvider }
        : {}),
      listFooter:
        lockedReason || note ? (
          <PickerNote locked={lockedReason}>{note}</PickerNote>
        ) : null,
      ...(showReasoningEffort
        ? {
            effortColumn: (
              <fieldset disabled={fixed} className="contents">
                <ComposerEffortColumn traits={traits} />
              </fieldset>
            ),
            footer: (
              <fieldset disabled={fixed} className="contents">
                <ComposerPickerFooter traits={traits} />
              </fieldset>
            ),
          }
        : {}),
    },
  }
}
