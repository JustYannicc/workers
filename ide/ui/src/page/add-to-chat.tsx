/* Handing text from the IDE to the chat beside it, and saying so where it
   could not land. */

import type { Host } from '@iii-dev/console-ui'
import { type ReactNode, useEffect, useState } from 'react'

/** Where "Add to Chat" put the text: in a chat's composer, or nowhere,
    because several chats are open and the console would not guess. */
export type ReferenceDelivery = 'composed' | 'ambiguous'

/** `inline` joins the sentence being written; otherwise the text starts on a
    line of its own. */
export type AddToChat = (text: string, inline?: boolean) => ReferenceDelivery

/** To THE chat, the console's own, beside this pane: the one chat open in the
    workspace, or a new chat column to the right of the IDE when there is none.
    With several chats open the console does not guess. Undefined on a console
    that takes no text from a page. */
export function addToChat(compose: NonNullable<Host['chat']>['compose']): AddToChat | undefined {
  if (!compose) return undefined
  return (text, inline = true) =>
    compose({ text, inline, beside: 'ext:ide', ifUnambiguous: true }) === 'ambiguous' ? 'ambiguous' : 'composed'
}

/** How long a note stays over the code. */
const NOTE_MS = 4000

/** What happened to the text, said for a moment over the code: the place it
    shows in, and the way to say it. */
export function useChatNote(): [ReactNode, (note: string) => void] {
  const [note, setNote] = useState<string | null>(null)
  useEffect(() => {
    if (note === null) return
    const timer = window.setTimeout(() => setNote(null), NOTE_MS)
    return () => window.clearTimeout(timer)
  }, [note])
  return [
    // Always mounted, so a screen reader hears each note as it lands.
    <div key="note" className="shui-editor-toast-region" aria-live="polite" aria-atomic="true">
      {note ? (
        <div key={note} className="shui-editor-toast">
          {note}
        </div>
      ) : null}
    </div>,
    setNote,
  ]
}
