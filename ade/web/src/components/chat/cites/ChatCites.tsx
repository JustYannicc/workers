import { type ReactNode, type RefObject, useCallback, useState } from 'react'
import {
  CITE_MIME,
  type Cite,
  citeName,
  citeOf,
  whyNotCite,
} from '@/lib/cites/cite'
import type { CiteAnchor } from '@/lib/cites/selection'
import { attachToComposer, composerForSession } from '@/lib/composer-insert'
import { getSession } from '@/lib/sessions/api'
import type { Attachment, Message } from '@/types/chat'
import { SideChatToast } from '../side-chats'
import { CiteOpenContext, startCite } from './context'
import { SelectionToolbar } from './SelectionToolbar'
import { useCiteSource } from './use-cite-source'

/** A read that failed says nothing about the chat, so it is opened. */
const stillThere = (sessionId: string) =>
  getSession(sessionId).then(Boolean, () => true)

/**
 * Citing in one chat: the bar over marked text, the way from a quote back to
 * its source, and what there is to say about either.
 */
export function ChatCites({
  rootRef,
  sessionId,
  messagesRef,
  canCite,
  drafted,
  onAskInSideChat,
  children,
}: {
  /** Holds the transcript. */
  rootRef: RefObject<HTMLElement | null>
  sessionId: string
  messagesRef: RefObject<readonly Message[]>
  /** Whether the chat has a composer that takes quotes. */
  canCite: boolean
  /** What its draft holds now. */
  drafted: () => readonly Attachment[] | undefined
  onAskInSideChat?: (text: string, message: Message) => void
  children: ReactNode
}) {
  const [toast, setToast] = useState<{ seq: number; text: string } | null>(null)
  const say = useCallback(
    (text: string) =>
      setToast((current) => ({ seq: (current?.seq ?? 0) + 1, text })),
    [],
  )
  const open = useCiteSource({ rootRef, sessionId, say, exists: stillThere })
  const cite = (quote: Cite, anchor: CiteAnchor) => {
    const composer = composerForSession(sessionId)
    const present = (drafted() ?? []).flatMap((file) => citeOf(file) ?? [])
    const why = composer
      ? whyNotCite(present, quote)
      : 'This chat takes no message right now.'
    if (!composer || why) {
      say(why ?? '')
      return false
    }
    startCite(quote, anchor)
    const file = new File([JSON.stringify(quote)], citeName(quote), {
      type: CITE_MIME,
    })
    attachToComposer([file], composer)
    return true
  }
  return (
    <CiteOpenContext.Provider value={open}>
      {children}
      {canCite || onAskInSideChat ? (
        <SelectionToolbar
          rootRef={rootRef}
          messagesRef={messagesRef}
          sessionId={sessionId}
          onCite={canCite ? cite : undefined}
          onAskInSideChat={onAskInSideChat}
        />
      ) : null}
      <SideChatToast toast={toast} onDismiss={() => setToast(null)} />
    </CiteOpenContext.Provider>
  )
}
