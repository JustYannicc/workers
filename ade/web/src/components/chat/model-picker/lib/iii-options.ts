/**
 * What was chosen for a model beside effort and speed: kept with the chat, and
 * put together with both for a send. An agent's own mode is no option of the
 * model: the agent sets it itself (`options::set`), and a turn that carries it
 * is refused.
 */
import {
  buildExplicitProviderOptionSelectionsFromDescriptors,
  getProviderOptionDescriptors,
} from './model-options'
import type { ProviderOptionDescriptor, ProviderOptionSelection } from './types'

/**
 * What a chat keeps beside effort and speed after a change: what the model
 * offers as it is now, and what only another model has as it was. Null when
 * nothing of it changed.
 */
export function otherOptions(
  offered: ReadonlyArray<ProviderOptionDescriptor>,
  kept: ReadonlyArray<ProviderOptionSelection>,
  next: ReadonlyArray<ProviderOptionSelection>,
): ProviderOptionSelection[] | null {
  const here = new Set(offered.map(({ id }) => id))
  const now = next.filter(({ id }) => here.has(id))
  const before = new Map(kept.map(({ id, value }) => [id, value]))
  if (
    now.every(({ id, value }) => before.get(id) === value) &&
    kept.every(({ id }) => !here.has(id) || now.some((one) => one.id === id))
  )
    return null
  return [...kept.filter(({ id }) => !here.has(id)), ...now]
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
