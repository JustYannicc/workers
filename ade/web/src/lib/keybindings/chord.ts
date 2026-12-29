import { useMemo } from 'react'
import { formatBinding, shortcutPlatform } from './bindings'
import { type OwnKeys, useOwnKeys } from './own-keys'
import { bindingsFor, hoverTitle, type KeybindingActionId } from './registry'

/**
 * A registry action's first chord as a tooltip spells it inside a `Kbd`:
 * `⌘K` on a Mac, `Ctrl+K` elsewhere. `null` when the action has no binding.
 */
export function shortcutChord(
  id: KeybindingActionId,
  keys?: OwnKeys,
): string | null {
  const platform = shortcutPlatform()
  const binding = bindingsFor(id, platform, keys)[0]
  if (!binding) return null
  const caps = formatBinding(binding, platform)
  return platform === 'mac' ? caps.join('') : caps.join('+')
}

/** All the labels on a surface follow the same keyboard settings. */
export function useShortcutLabels() {
  const keys = useOwnKeys()
  return useMemo(
    () => ({
      bindingsFor: (id: KeybindingActionId, platform = shortcutPlatform()) =>
        bindingsFor(id, platform, keys),
      hoverTitle: (
        text: string,
        id: KeybindingActionId,
        platform = shortcutPlatform(),
      ) => hoverTitle(text, id, platform, keys),
      shortcutChord: (id: KeybindingActionId) => shortcutChord(id, keys),
    }),
    [keys],
  )
}
