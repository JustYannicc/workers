import type { AgentOption } from '@/lib/backend/acp-options'
import type { ModelId, ModelOption } from '@/types/chat'
import { optionDescriptorsOf } from '../model-picker/lib/iii-models'
import type {
  ProviderOptionDescriptor,
  ProviderOptionSelection,
} from '../model-picker/lib/types'
import type { AgentOptionsHandle } from './use-agent-options'

/** The option as the model lists it, where the agent has its own name for it. */
const asModelOption = ({ id, value, modelOption }: AgentOption) => ({
  id: modelOption?.id ?? id,
  value: modelOption?.value ?? value,
})

/**
 * What the agent's pill shows beside the model picker: its mode, and whatever
 * the model's own list does not have. An option in both would be set in two
 * places, and each would go on showing what was chosen there. Null when nothing
 * is left to show or to reset.
 */
export function pillOptions(
  handle: AgentOptionsHandle | null,
  model: ModelOption | undefined,
): AgentOptionsHandle | null {
  if (!handle || !model) return handle
  const inPicker = new Set(
    optionDescriptorsOf(model)
      .filter(({ role }) => role !== 'mode')
      .map(({ id }) => id),
  )
  const options = handle.view.options.filter(
    (option) => !inPicker.has(asModelOption(option).id),
  )
  if (options.length === handle.view.options.length) return handle
  return options.length > 0 || handle.view.chosen
    ? { ...handle, view: { ...handle.view, options } }
    : null
}

/**
 * The models with the values the agent has in this chat, for the picker to show
 * until something is chosen there: one set in the pill, before the picker had
 * the option, goes on counting.
 */
export function withAgentValues(
  models: ModelOption[],
  current: ModelId | null,
  handle: AgentOptionsHandle | null,
): ModelOption[] {
  const values = new Map(
    handle?.view.options.map(asModelOption).map(({ id, value }) => [id, value]),
  )
  if (values.size === 0) return models
  return models.map((model) =>
    model.id !== current || !model.optionDescriptors
      ? model
      : {
          ...model,
          optionDescriptors: model.optionDescriptors.map((descriptor) => {
            const value = values.get(descriptor.id)
            if (descriptor.type === 'boolean')
              return typeof value === 'boolean'
                ? { ...descriptor, currentValue: value }
                : descriptor
            return typeof value === 'string'
              ? { ...descriptor, currentValue: value }
              : descriptor
          }),
        },
  )
}

/**
 * A send's options with those the agent has in this chat and nobody chose in the
 * picker since: what a list leaves out goes back to the model's own, and the
 * first pick there would reset all that was set in the pill before.
 */
export function withAgentChoices(
  chosen: ProviderOptionSelection[],
  offered: ReadonlyArray<ProviderOptionDescriptor>,
  handle: AgentOptionsHandle | null,
): ProviderOptionSelection[] {
  if (!handle?.view.chosen) return chosen
  const has = new Set(chosen.map(({ id }) => id))
  const kept = handle.view.options
    .map(asModelOption)
    .flatMap(({ id, value }): ProviderOptionSelection[] => {
      const descriptor = offered.find((one) => one.id === id)
      if (!descriptor || descriptor.role === 'mode' || has.has(id)) return []
      const known =
        descriptor.type === 'boolean'
          ? typeof value === 'boolean'
          : descriptor.options.some((option) => option.id === value)
      return known && value !== null ? [{ id, value }] : []
    })
  return [...chosen, ...kept]
}
