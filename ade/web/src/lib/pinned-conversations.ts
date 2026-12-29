import { useMemo } from 'react'
import type { ChatPinning } from '@/hooks/use-chat-pinning'
import { savedState, useSavedState } from '@/hooks/use-saved-state'
import type { PinPlace } from './chat-pins'
import { errText } from './errors'
import { tellListFailure } from './list-failure'

/**
 * Pinned chats: the conversations the reader keeps at the top of the sidebar.
 * The engine keeps them where it can (`session::pin`); on another they are a
 * list of ids in this browser.
 */
export const PINNED_CONVERSATIONS_KEY = 'iii-chat-pinned'

const SAVED_PINS = savedState<readonly string[]>({
  key: PINNED_CONVERSATIONS_KEY,
  parse(raw) {
    try {
      const parsed: unknown = JSON.parse(raw ?? '[]')
      return Array.isArray(parsed)
        ? parsed.filter((id): id is string => typeof id === 'string')
        : []
    } catch {
      return []
    }
  },
  format: (ids) =>
    ids.length === 0 ? null : JSON.stringify([...new Set(ids)]),
})

/** Toggle one id; newest pins go first so the Pinned section reads newest-first. */
export function togglePinnedId(ids: readonly string[], id: string): string[] {
  return ids.includes(id) ? ids.filter((x) => x !== id) : [id, ...ids]
}

/** Pin `id` at a place (an unpin taken back), or unpin it with `null`. */
export function setPinnedAt(
  ids: readonly string[],
  id: string,
  at: number | null,
): readonly string[] {
  if (at === null) return ids.includes(id) ? ids.filter((x) => x !== id) : ids
  if (ids.includes(id)) return ids
  return [...ids.slice(0, at), id, ...ids.slice(at)]
}

/**
 * Move `id` to land just before or after `targetId` (a drag dropped on a
 * row's upper or lower half). Unknown ids, or a drop on itself, change
 * nothing.
 */
export function movePinnedId(
  ids: readonly string[],
  id: string,
  targetId: string,
  place: 'before' | 'after',
): readonly string[] {
  if (id === targetId || !ids.includes(id) || !ids.includes(targetId))
    return ids
  const rest = ids.filter((x) => x !== id)
  const at = rest.indexOf(targetId) + (place === 'after' ? 1 : 0)
  const next = [...rest.slice(0, at), id, ...rest.slice(at)]
  return next.every((x, i) => x === ids[i]) ? ids : next
}

/** Tests: what this browser has pinned. */
export const loadPinnedConversationIds = SAVED_PINS.get
export const savePinnedConversationIds = (ids: readonly string[]) =>
  SAVED_PINS.set(ids)

/** The pins this browser keeps by itself: all of them on an engine without
 *  `session::pin`, else those that have not arrived there yet. */
export const browserPins = {
  useValue: () => useSavedState(SAVED_PINS)[0],
  read: SAVED_PINS.get,
  drop: (id: string) =>
    SAVED_PINS.set((current) => setPinnedAt(current, id, null)),
}

type Pinning = Pick<ChatPinning, 'available' | 'ids' | 'now' | 'set'>

/**
 * The pinned chats and what can be done to them, kept by the engine where it
 * can. Each change answers whether it stands; one that doesn't is taken back
 * and said at the foot of the list.
 */
export function usePinnedConversations(pinning?: Pinning) {
  const here = browserPins.useValue()
  const engine = pinning?.available ? pinning : undefined
  const kept = engine?.ids
  const pinnedIds = useMemo(
    () => (kept ? [...kept, ...here.filter((id) => !kept.includes(id))] : here),
    [kept, here],
  )
  const pinned = useMemo(() => new Set(pinnedIds), [pinnedIds])
  const now = engine?.now
  const set = engine?.set
  const change = useMemo(() => {
    const local = (next: (ids: readonly string[]) => readonly string[]) => {
      SAVED_PINS.set(next)
      return Promise.resolve(true)
    }
    const ask = async (id: string, to: PinPlace | null): Promise<boolean> => {
      const result = await set?.(id, to)
      if (result?.error === undefined) return true
      tellListFailure(
        `The chat was not ${to ? 'pinned' : 'unpinned'}: ${errText(result.error)}`,
      )
      return false
    }
    /** Put a pin back where it was, or take it off with `null`. */
    const setPin = (id: string, at: number | null): Promise<boolean> => {
      if (!now) return local((ids) => setPinnedAt(ids, id, at))
      if (at === null) {
        // Not arrived yet, or on its way: it is not to arrive later.
        browserPins.drop(id)
        return now().includes(id) ? ask(id, null) : Promise.resolve(true)
      }
      const others = now().filter((other) => other !== id)
      const over = others[Math.min(at, others.length) - 1]
      return ask(id, over ? { below: over } : { above: others[0] })
    }
    return {
      setPin,
      togglePin: (id: string): Promise<boolean> => {
        if (!now) return local((ids) => togglePinnedId(ids, id))
        const is = now().includes(id) || browserPins.read().includes(id)
        return is ? setPin(id, null) : ask(id, {})
      },
      movePin: (
        id: string,
        targetId: string,
        place: 'before' | 'after',
      ): Promise<boolean> => {
        if (!now) return local((ids) => movePinnedId(ids, id, targetId, place))
        if (id === targetId || !now().includes(targetId))
          return Promise.resolve(true)
        return ask(
          id,
          place === 'before' ? { above: targetId } : { below: targetId },
        )
      },
    }
  }, [now, set])
  return { pinnedIds, pinned, inEngine: engine !== undefined, ...change }
}
