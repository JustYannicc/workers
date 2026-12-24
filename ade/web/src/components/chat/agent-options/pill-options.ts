import type { ModelOption } from '@/types/chat'
import { optionDescriptorsOf } from '../model-picker/lib/iii-models'
import type { AgentOptionsHandle } from './use-agent-options'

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
  const options = handle.view.options.filter(({ id }) => !inPicker.has(id))
  if (options.length === handle.view.options.length) return handle
  return options.length > 0 || handle.view.chosen
    ? { ...handle, view: { ...handle.view, options } }
    : null
}
