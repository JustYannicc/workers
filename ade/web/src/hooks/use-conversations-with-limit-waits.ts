import { useMemo } from 'react'
import type { CarriesOn } from '@/hooks/use-limit-waits'
import { joinedCopies } from '@/lib/joined-copies'
import type { Conversation } from '@/types/chat'

const withCarriesOn = joinedCopies<CarriesOn | undefined>((c, carriesOn) => {
  if (carriesOn) return { ...c, carriesOn }
  const { carriesOn: _gone, ...rest } = c
  return rest
})

/** Join the chats that go on after their usage limit onto the list, keeping
 *  every untouched row's identity. */
export function withLimitWaits(
  conversations: Conversation[],
  waits: ReadonlyMap<string, CarriesOn>,
): Conversation[] {
  let changed = false
  const next = conversations.map((c) => {
    const carriesOn = waits.get(c.id)
    if (carriesOn === c.carriesOn) return c
    changed = true
    return withCarriesOn(c, carriesOn)
  })
  return changed ? next : conversations
}

/** `withLimitWaits`, memoised on its inputs. */
export function useConversationsWithLimitWaits(
  conversations: Conversation[],
  waits: ReadonlyMap<string, CarriesOn>,
): Conversation[] {
  return useMemo(
    () => withLimitWaits(conversations, waits),
    [conversations, waits],
  )
}
