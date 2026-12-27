/* Handing text from the IDE to the chat beside it. React-free so the tests can
   import it. */

import type { ComposeResult, Host } from '@iii-dev/console-ui'

/** `inline` joins the sentence being written; otherwise the text starts on a
    line of its own. */
export type AddToChat = (text: string, inline?: boolean) => ComposeResult

/** To THE chat, the console's own, beside this pane: the one chat open in the
    workspace, or a new chat column to the right of the IDE when there is none.
    With several chats open the console does not guess. Undefined on a console
    that takes no text from a page. */
export function addToChat(compose: NonNullable<Host['chat']>['compose']): AddToChat | undefined {
  if (!compose) return undefined
  return (text, inline = true) => {
    const result = compose({ text, inline, beside: 'ext:ide', ifUnambiguous: true })
    return result === 'ambiguous' || result === 'unavailable' ? result : 'composed'
  }
}

/** Why `what` was copied and not added. */
export function whyCopied(result: ComposeResult, what: string): string {
  return result === 'ambiguous'
    ? `More than one chat is open, so ${what} was copied. Paste it into the one you mean.`
    : `No chat can open in this window, so ${what} was copied. Paste it into any chat.`
}
