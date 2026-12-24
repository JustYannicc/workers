/**
 * iii's models in the shape the picker reads, and what was chosen for one in
 * the two fields a chat keeps (`thinkingLevel`, `speed`).
 */
import {
  DEFAULT_SPEED,
  type ModelId,
  type ModelOption,
  SPEED_FAST,
  type SpeedLevel,
  THINKING_LEVELS,
  THINKING_OFF,
  type ThinkingLevel,
} from '@/types/chat'
import {
  formatModelLabel,
  modelNameFromId,
  providerForModel,
} from '../../model-picker-presentation'
import type { ModelEsque } from '../providerIconUtils'
import type {
  ProviderOptionChoice,
  ProviderOptionDescriptor,
  ProviderOptionSelection,
} from './types'

const DEFAULT = 'default'
const EFFORT = 'effort'
const FAST_MODE = 'fastMode'
const SERVICE_TIER = 'serviceTier'
/** Least to most: providers list their levels in an order of their own. */
const EFFORT_ORDER = ['minimal', 'low', 'medium', 'high', 'xhigh', 'max']

/** A level's name: `Default`, `High`, `Extra High`. */
export const choiceLabel = (id: string) =>
  id === 'xhigh' ? 'Extra High' : id.charAt(0).toUpperCase() + id.slice(1)

/** The effort of a row that only has the older fields. */
function effortFromFields(option: ModelOption): ProviderOptionDescriptor[] {
  const listed =
    option.reasoningEfforts ??
    (option.supportsThinking
      ? THINKING_LEVELS.map((effort) => ({ effort, description: undefined }))
      : [])
  const rank = (effort: string) => {
    const at = EFFORT_ORDER.indexOf(effort)
    return at < 0 ? EFFORT_ORDER.length : at
  }
  const levels = listed
    .filter(({ effort }) => ![DEFAULT, THINKING_OFF, 'none'].includes(effort))
    .sort((a, b) => rank(a.effort) - rank(b.effort))
  if (levels.length === 0) return []
  const own = levels.find((level) => 'default' in level && level.default)
  const options: ProviderOptionChoice[] = [
    {
      id: DEFAULT,
      label: own ? `Default (${choiceLabel(own.effort)})` : 'Default',
      description: 'What the model does by itself',
      isDefault: true,
    },
    ...(option.supportsThinkingOff
      ? [{ id: THINKING_OFF, label: 'Off', description: 'No reasoning' }]
      : []),
    ...levels.map(({ effort, description }) => ({
      id: effort,
      label: choiceLabel(effort),
      ...(description ? { description } : {}),
    })),
  ]
  return [
    {
      id: EFFORT,
      label: 'Reasoning',
      type: 'select',
      role: 'reasoning',
      options,
    },
  ]
}

function speedFromFields({
  speeds = [],
}: ModelOption): ProviderOptionDescriptor[] {
  if (speeds.length === 0) return []
  if (speeds.length === 1 && speeds[0].speed === SPEED_FAST)
    return [
      {
        id: FAST_MODE,
        label: 'Fast Mode',
        type: 'boolean',
        ...(speeds[0].description
          ? { description: speeds[0].description }
          : {}),
      },
    ]
  return [
    {
      id: SERVICE_TIER,
      label: 'Speed',
      type: 'select',
      options: [
        { id: DEFAULT, label: 'Standard', isDefault: true },
        ...speeds.map(({ speed, description }) => ({
          id: speed,
          label: choiceLabel(speed),
          ...(description ? { description } : {}),
        })),
      ],
    },
  ]
}

/** What can be chosen for a model: its own list, else what the older fields say. */
export function optionDescriptorsOf(
  option: ModelOption,
): ReadonlyArray<ProviderOptionDescriptor> {
  return (
    option.optionDescriptors ?? [
      ...effortFromFields(option),
      ...speedFromFields(option),
    ]
  )
}

/**
 * A harness's models for the picker. The provider is named only where the same
 * model comes from two of them. The chat's own model stays, marked as
 * unavailable, while its provider is away; not while the list is being read.
 */
export function pickerModels(
  options: ReadonlyArray<ModelOption>,
  input: {
    providerName: (providerId: string) => string
    current?: ModelId | null
    loading?: boolean
  },
): ModelEsque[] {
  const names = options.map((option) => formatModelLabel(option.label))
  const models = options.map((option, index): ModelEsque => {
    const name = names[index]
    const provider = providerForModel(option.id)
    const twice = names.indexOf(name) !== names.lastIndexOf(name)
    return {
      slug: option.id,
      name,
      ...(twice && provider
        ? { subProvider: input.providerName(provider) }
        : {}),
      ...(option.older ? { isLegacy: true } : {}),
      capabilities: { optionDescriptors: optionDescriptorsOf(option) },
    }
  })
  const { current } = input
  if (
    !current ||
    input.loading ||
    options.some((option) => option.id === current)
  )
    return models
  return [
    { slug: current, name: modelNameFromId(current), isUnavailable: true },
    ...models,
  ]
}

/** The options a chat's two fields can keep; without a speed only the effort. */
export const storedInFields =
  (withSpeed: boolean) =>
  ({ id }: ProviderOptionDescriptor) =>
    id === EFFORT || (withSpeed && (id === FAST_MODE || id === SERVICE_TIER))

export interface ChosenFields {
  thinkingLevel: ThinkingLevel
  speed: SpeedLevel
}

/** The chat's two fields as choices of the model's list; what it lacks is left out. */
export function selectionsFromFields(
  descriptors: ReadonlyArray<ProviderOptionDescriptor>,
  { thinkingLevel, speed }: ChosenFields,
): ProviderOptionSelection[] {
  return descriptors.flatMap((descriptor): ProviderOptionSelection[] => {
    const { id } = descriptor
    if (descriptor.type === 'boolean')
      return id === FAST_MODE ? [{ id, value: speed === SPEED_FAST }] : []
    const value =
      id === EFFORT
        ? thinkingLevel
        : id === SERVICE_TIER && speed !== DEFAULT_SPEED
          ? speed
          : null
    return value !== null && descriptor.options.some((one) => one.id === value)
      ? [{ id, value }]
      : []
  })
}

/** The other way, for a harness and a chat that only know the two fields. */
export function fieldsFromSelections(
  selections: ReadonlyArray<ProviderOptionSelection> | undefined,
): ChosenFields {
  const chosen = (id: string) =>
    selections?.find((selection) => selection.id === id)?.value
  const effort = chosen(EFFORT)
  const tier = chosen(SERVICE_TIER)
  return {
    thinkingLevel: typeof effort === 'string' ? effort : DEFAULT,
    speed:
      chosen(FAST_MODE) === true
        ? SPEED_FAST
        : typeof tier === 'string' && tier !== DEFAULT
          ? tier
          : DEFAULT_SPEED,
  }
}
