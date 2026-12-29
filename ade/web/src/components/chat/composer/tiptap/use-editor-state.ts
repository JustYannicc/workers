import type { Editor } from '@tiptap/core'
import { useCallback, useSyncExternalStore } from 'react'

// TipTap can mount a new view on the same editor. The DOM and its listeners
// belong to that view alone. An unmounted editor exposes a throwing proxy.
export function useEditorView(editor: Editor | null) {
  const subscribe = useCallback(
    (changed: () => void) => {
      editor?.on('mount', changed)
      editor?.on('unmount', changed)
      return () => {
        editor?.off('mount', changed)
        editor?.off('unmount', changed)
      }
    },
    [editor],
  )
  return useSyncExternalStore(
    subscribe,
    () => (editor && !editor.isDestroyed ? editor.view : null),
    () => null,
  )
}

/** What a plugin of the editor knows, again after each change. */
export function useEditorState<T>(
  editor: Editor | null,
  read: (state: Editor['state']) => T,
  empty: T,
): T {
  const subscribe = useCallback(
    (changed: () => void) => {
      editor?.on('transaction', changed)
      editor?.on('mount', changed)
      editor?.on('unmount', changed)
      return () => {
        editor?.off('transaction', changed)
        editor?.off('mount', changed)
        editor?.off('unmount', changed)
      }
    },
    [editor],
  )
  return useSyncExternalStore(
    subscribe,
    () => (editor && !editor.isDestroyed ? read(editor.state) : empty),
    () => empty,
  )
}
