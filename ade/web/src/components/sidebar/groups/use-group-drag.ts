import { type DragEvent, useCallback, useEffect, useState } from 'react'

/** Over no group, for a chat that is in one: letting go takes it out. */
const OUT = ''

/**
 * Dragging a chat into a group, onto its heading or between its chats, and out
 * of one, anywhere else. The items say which group they stand in
 * (`data-chat-group`), so the rows themselves need to know nothing. A chat that
 * is moved among pins or a project's chats at the same time keeps that until it
 * comes over a group.
 */
export function useGroupDrag({
  groupOf,
  onEnterGroup,
  join,
  leave,
}: {
  groupOf: (id: string) => string | undefined
  /** It is over a group now: whatever else its place showed is off. */
  onEnterGroup: () => void
  join: (id: string, groupId: string) => void
  leave: (id: string) => void
}) {
  const [drag, setDrag] = useState<{ id: string; from?: string } | null>(null)
  const [over, setOver] = useState<string | null>(null)
  const reset = useCallback(() => {
    setDrag(null)
    setOver(null)
  }, [])
  // It can end anywhere, and its row may be gone by then.
  useEffect(() => {
    if (!drag) return
    window.addEventListener('dragend', reset)
    window.addEventListener('drop', reset)
    return () => {
      window.removeEventListener('dragend', reset)
      window.removeEventListener('drop', reset)
    }
  }, [drag, reset])
  return {
    id: drag?.id,
    /** The group a chat would join if it were let go now. */
    into: over || undefined,
    start(id: string, event: DragEvent) {
      event.dataTransfer.effectAllowed = 'move'
      event.dataTransfer.setData('application/x-iii-chat-list-item', id)
      // After the browser has taken the picture that follows the pointer.
      requestAnimationFrame(() => setDrag({ id, from: groupOf(id) }))
    },
    /** For the list, on the way down: a row may keep the event for itself. */
    track(event: DragEvent) {
      if (!drag) return
      const group = (event.target as Element).closest<HTMLElement>(
        '[data-chat-group]',
      )?.dataset.chatGroup
      const next = group
        ? group === drag.from
          ? null
          : group
        : drag.from && OUT
      if ((next ?? null) === over) return
      setOver(next ?? null)
      if (next) onEnterGroup()
    },
    /** Whether letting go did something with a group. */
    drop(): boolean {
      if (!drag || over === null) {
        reset()
        return false
      }
      if (over === OUT) leave(drag.id)
      else join(drag.id, over)
      reset()
      return true
    },
  }
}
