import { type ComponentType, useEffect } from 'react'
import { usePart } from '@/hooks/use-part-choices'
import { clearPartMarks, readCodeLook } from '@/lib/chat-parts'
import { registerPageCommands } from '@/lib/page-commands'
import { partCommands } from '@/lib/parts/part-commands'
import { createPartKind, type PartOffer } from '@/lib/parts/part-kind'
import type {
  EmptyChatProps,
  LookOffer,
  PageCommand,
} from '@/types/injectable-ui'

/**
 * What an empty chat shows above and below the message box. A look arranges
 * the console's ready pieces: the question, and what can be started from here.
 * The message box stands between the two and is never part of a look, and a
 * chat that can't start yet (no model, no harness) says so itself.
 */
export interface EmptyChatLook extends PartOffer {
  Component: ComponentType<EmptyChatProps>
}

/** As the console draws it by itself, without a look around it. */
export interface WholeEmptyChat extends PartOffer {
  whole: true
}

/** A worker's: its code comes once it is chosen. */
export type WorkerEmptyChat = ReturnType<
  typeof readCodeLook<{ default: ComponentType<EmptyChatProps> }>
>

export const OWN_EMPTY_CHAT = 'ade:own'

export const emptyChats = createPartKind<
  EmptyChatLook | WholeEmptyChat | WorkerEmptyChat
>({
  entry: 'console-empty-chat',
  standard: OWN_EMPTY_CHAT,
  // The person tries it again: what an earlier start left is forgotten.
  onChoose: (key) => clearPartMarks(emptyChatMark(key)),
})

/** Beside a chat list of the same name, which has marks of its own. */
export const emptyChatMark = (key: string) => `empty-chat:${key}`

/** What a worker offers, checked: throws at the call that got it wrong. */
export const readEmptyChat = (
  offer: LookOffer<'empty-chat'>,
  scope: string,
  path: string,
  readRevision?: () => string,
): WorkerEmptyChat => readCodeLook(offer, scope, path, readRevision)

/** A module of the scope has new code: its looks load again. */
export function refreshEmptyChats(scope: string): void {
  const isMine = (
    offer: ReturnType<typeof emptyChats.view>['offers'][number],
  ): offer is WorkerEmptyChat => 'load' in offer && offer.scope === scope
  if (!emptyChats.view().offers.some(isMine)) return
  emptyChats.update((offer) =>
    isMine(offer) ? { ...offer, revision: offer.readRevision() } : offer,
  )
}

export const emptyChatCommands = (
  offers?: readonly PartOffer[],
): PageCommand[] =>
  partCommands(
    emptyChats,
    {
      id: 'empty-chat',
      label: 'Empty chat',
      detail: 'What a new chat shows',
      keywords: ['new', 'welcome', 'question', 'suggestions', 'look'],
    },
    offers,
  )

/** The palette's rows, there whatever is on screen. Mounted by `App`. */
export function useEmptyChatCommands(): void {
  const { offers } = usePart(emptyChats)
  useEffect(
    () =>
      registerPageCommands({
        pageId: 'empty-chat',
        pageTitle: 'Chat',
        source: 'worker',
        commands: emptyChatCommands(offers),
      }),
    [offers],
  )
}
