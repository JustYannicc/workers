import type { ReactNode } from 'react'
import { ChatName, useChatTitle } from '@/components/chat/chat-name/ChatName'
import { Pressable } from '@/components/ui/Pressable'
import { useOpenMessageFile } from '@/lib/file-navigation'
import {
  canOpenMentionSession,
  openMentionSession,
} from '@/lib/mentions/open-session'
import { requestPanelOpen } from '@/lib/panel-context'
import { getExtPage } from '@/lib/ui-slots'
import type {
  FunctionCallRowSummary,
  FunctionCallRowTarget,
} from '@/types/injectable-ui'

/**
 * What a click on the row's named thing does, or null when nothing here can
 * open it (no chat surface, the worker's page is gone): the name then stays
 * plain text. Web addresses are links of their own, not actions.
 */
export function useRowTargetOpener(
  target: FunctionCallRowTarget | undefined,
): (() => void | Promise<void>) | null {
  const openFile = useOpenMessageFile()
  if (!target || 'url' in target) return null
  if ('session' in target) {
    return canOpenMentionSession()
      ? () => void openMentionSession(target.session)
      : null
  }
  if ('file' in target) {
    const { file: path, line } = target
    return openFile
      ? () =>
          openFile({
            path,
            ...(line === undefined ? {} : { range: { from: line, to: line } }),
          })
      : null
  }
  return getExtPage(target.page)
    ? () =>
        void requestPanelOpen({ pageId: target.page, context: target.context })
    : null
}

/** A summary's title and link, and where in the title the link's text is. */
export interface RowWords {
  title: string
  link?: NonNullable<FunctionCallRowSummary['link']>
  linkAt: number
}

/**
 * The words of a row, with a chat they name under its title as it is now: a
 * worker words its row once, and a chat can be renamed after that. Also where
 * the chat cannot be opened. `foreign`: the call ran elsewhere, so a chat it
 * names is none of this console's.
 */
export function useRowWords(
  summary: FunctionCallRowSummary | null,
  foreign: boolean,
): RowWords | null {
  const link = summary?.link
  const session =
    link && !foreign && 'session' in link.to ? link.to.session : undefined
  const chat = useChatTitle(session, link?.text)
  if (!summary) return null
  const { title } = summary
  if (!link) return { title, linkAt: -1 }
  // The thing comes last in most sentences, and its name can hold the verb.
  const linkAt = title.lastIndexOf(link.text)
  if (!session) return { title, link, linkAt }
  // A title is stored as it was given, line breaks included.
  const name = chat.title.replace(/\s+/g, ' ')
  return {
    title: `${title.slice(0, linkAt)}${name}${title.slice(linkAt + link.text.length)}`,
    link: { text: name, to: link.to },
    linkAt,
  }
}

/** A summary's title with the thing it names clickable. */
export function RowTitle({
  title,
  link,
  linkAt,
  onOpen,
  onError,
}: {
  title: string
  link: NonNullable<FunctionCallRowSummary['link']>
  linkAt: number
  onOpen: (() => void | Promise<void>) | null
  /** Why the thing could not be opened; null when a new try begins. */
  onError: (message: string | null) => void
}): ReactNode {
  const named =
    'session' in link.to ? (
      <ChatName
        className="chat-tool-row__link"
        sessionId={link.to.session}
        fallbackTitle={link.text}
      />
    ) : 'url' in link.to ? (
      <a
        className="chat-tool-row__link"
        href={link.to.url}
        target="_blank"
        rel="noopener noreferrer"
      >
        {link.text}
      </a>
    ) : onOpen ? (
      <Pressable
        className="chat-tool-row__link"
        data-message-action="open-target"
        onClick={async () => {
          onError(null)
          try {
            await onOpen()
          } catch (cause) {
            onError(
              cause instanceof Error
                ? cause.message
                : 'Could not open this. Try again.',
            )
          }
        }}
      >
        {link.text}
      </Pressable>
    ) : (
      link.text
    )
  return (
    <span className="chat-tool-row__sentence">
      <span>{title.slice(0, linkAt)}</span>
      {named}
      <span>{title.slice(linkAt + link.text.length)}</span>
    </span>
  )
}
