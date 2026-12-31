import { type ComponentType, useEffect } from 'react'
import { usePart } from '@/hooks/use-part-choices'
import { clearPartMarks, readCodeLook } from '@/lib/chat-parts'
import { registerPageCommands } from '@/lib/page-commands'
import { partEntries } from '@/lib/part-entries'
import { partCommands } from '@/lib/parts/part-commands'
import { createPartKind, type PartOffer } from '@/lib/parts/part-kind'
import type {
  LookOffer,
  MessageLookProps,
  PageCommand,
} from '@/types/injectable-ui'

/**
 * How what the person writes and what the agent answers is drawn. A look is
 * handed `from`, `at`, `continues`, `working`, `narrow` and three ready pieces
 * to arrange. Who wrote a message is drawn by the console, outside the look's
 * area, and so is everything else in a conversation: calls, questions,
 * notices, what a machine sent.
 */
export interface MessageLook extends PartOffer {
  /** Where the console puts who wrote it; above on a narrow screen. */
  author: 'beside' | 'above'
  Component: ComponentType<MessageLookProps>
}

/** The console's own bubble: `Message` draws all of it, sign included. */
export interface WholeMessageLook extends PartOffer {
  whole: true
}

/** A worker's: its code comes once it is chosen. */
export type WorkerMessageLook = Omit<MessageLook, 'Component'> &
  ReturnType<typeof readCodeLook<{ default: ComponentType<MessageLookProps> }>>

export const BUBBLE_LOOK = 'ade:bubble'

export const messageLooks = createPartKind<
  MessageLook | WholeMessageLook | WorkerMessageLook
>({
  entry: partEntries.chatMessage,
  standard: BUBBLE_LOOK,
  // The person tries it again: what an earlier start left is forgotten.
  onChoose: (key) => clearPartMarks(messageMark(key)),
})

/** Beside a chat list of the same name, which has marks of its own. */
export const messageMark = (key: string) => `chat-message:${key}`

/** What a worker offers, checked: throws at the call that got it wrong. */
export function readMessageLook(
  { author = 'above', ...offer }: LookOffer<'chat-message'>,
  scope: string,
  path: string,
  readRevision?: () => string,
): WorkerMessageLook {
  if (author !== 'beside' && author !== 'above')
    throw new Error('looks.offer: author is one of beside, above')
  return { ...readCodeLook(offer, scope, path, readRevision), author }
}

/** A module of the scope has new code: its looks load again. */
export function refreshMessageLooks(scope: string): void {
  const isMine = (
    offer: ReturnType<typeof messageLooks.view>['offers'][number],
  ): offer is WorkerMessageLook => 'load' in offer && offer.scope === scope
  if (!messageLooks.view().offers.some(isMine)) return
  messageLooks.update((offer) =>
    isMine(offer) ? { ...offer, revision: offer.readRevision() } : offer,
  )
}

export const messageLookCommands = (
  offers?: readonly PartOffer[],
): PageCommand[] =>
  partCommands(
    messageLooks,
    {
      id: 'chat-message',
      label: 'Messages',
      detail: 'How messages are drawn',
      keywords: ['bubble', 'letter', 'compact', 'look'],
    },
    offers,
  )

/** The palette's rows, there whatever is on screen. Mounted by `App`. */
export function useMessageLookCommands(): void {
  const { offers } = usePart(messageLooks)
  useEffect(
    () =>
      registerPageCommands({
        pageId: 'chat-message',
        pageTitle: 'Chat',
        source: 'worker',
        commands: messageLookCommands(offers),
      }),
    [offers],
  )
}
