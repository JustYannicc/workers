/**
 * What was chosen for a model beside effort and speed: kept with the chat, and
 * put together with both for a send. An agent's own mode is no option of the
 * model: the agent sets it itself (`options::set`), and a turn that carries it
 * is refused.
 */
import {
  buildExplicitProviderOptionSelectionsFromDescriptors,
  getProviderOptionCurrentValue,
  getProviderOptionDescriptors,
} from './model-options'
import type { ProviderOptionDescriptor, ProviderOptionSelection } from './types'

/** Of all the picker writes back after a click, what the click changed. */
export function changedOptions(
  descriptors: ReadonlyArray<ProviderOptionDescriptor>,
  chosen: ReadonlyArray<ProviderOptionSelection>,
  next: ReadonlyArray<ProviderOptionSelection>,
): ProviderOptionSelection[] {
  // As the column reads it: some options show nothing until one was chosen.
  const selection = { instanceId: '', model: '', options: chosen }
  const shown = new Map(
    getProviderOptionDescriptors({
      caps: { optionDescriptors: descriptors },
      selections: chosen,
    }).map((descriptor) => [
      descriptor.id,
      getProviderOptionCurrentValue(descriptor, selection),
    ]),
  )
  return next.filter(({ id, value }) => shown.get(id) !== value)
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
