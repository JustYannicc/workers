/**
 * The picker writes all of a model's options back together. An agent's own
 * mode is among them but is no option of the model: the agent sets it itself
 * (`options::set`), and a turn that carries it in `model_options` is refused.
 * So a change is taken apart here, on the way out.
 */
import {
  buildExplicitProviderOptionSelectionsFromDescriptors,
  getProviderOptionDescriptors,
} from './model-options'
import type { ProviderOptionDescriptor, ProviderOptionSelection } from './types'

export interface OptionChange {
  /** What goes with a send, as `options.model_options`. */
  modelOptions: ProviderOptionSelection[]
  /** The modes that changed, for the agent. */
  modes: ProviderOptionSelection[]
}

export function splitOptionChange(
  descriptors: ReadonlyArray<ProviderOptionDescriptor>,
  next: ReadonlyArray<ProviderOptionSelection> | undefined,
): OptionChange {
  const modes = new Map(
    descriptors
      .filter((descriptor) => descriptor.role === 'mode')
      .map((descriptor) => [
        descriptor.id,
        descriptor.type === 'boolean'
          ? descriptor.currentValue
          : (descriptor.currentValue ??
            descriptor.options.find((option) => option.isDefault)?.id),
      ]),
  )
  const chosen = next ?? []
  return {
    modelOptions: chosen.filter(({ id }) => !modes.has(id)),
    modes: chosen.filter(
      ({ id, value }) => modes.has(id) && modes.get(id) !== value,
    ),
  }
}

/**
 * What goes with a send on this model, as `options.model_options`: of what was
 * chosen, only what the model lists, and a value it lacks as its default. What
 * is left over from the model before is refused, as a mode is.
 */
export function modelOptionsForSend(
  descriptors: ReadonlyArray<ProviderOptionDescriptor>,
  chosen: ReadonlyArray<ProviderOptionSelection> | undefined,
): ProviderOptionSelection[] | undefined {
  // Nothing was chosen in this chat: an agent profile's effort stands.
  if (!chosen) return undefined
  const own = descriptors.filter((descriptor) => descriptor.role !== 'mode')
  return (
    buildExplicitProviderOptionSelectionsFromDescriptors(
      getProviderOptionDescriptors({
        caps: { optionDescriptors: own },
        selections: chosen,
      }),
      chosen,
    ) ?? []
  )
}
