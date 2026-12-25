import { Eye, Link, MessageSquareText } from '@iii-workers/icons'
import { useQuery } from '@tanstack/react-query'
import { Fragment, useState } from 'react'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/shadcn/dropdown-menu'
import { IconButton } from '@/components/ui/IconButton'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import { requestChatShown } from '@/lib/chat-requests'
import { citeAttachment } from '@/lib/cites/cite'
import { requestComposerFocus } from '@/lib/composer-insert'
import { useConversationsCtxOptional } from '@/lib/conversations-context'
import { fetchFunctionsCatalog } from '@/lib/functions-catalog'
import { linkErrorText, linkedItems, linkItem } from '@/lib/linked-items'
import { useItemActions } from '../item-actions'
import { webUrl } from '../ServiceLink'
import { materialOf, watchText } from './material'

const LIVE = new Set(['open', 'draft'])

/** Whether the item's worker can tell a chat about news of it. */
function useCanWatch(worker: string): boolean {
  const { data } = useQuery({
    queryKey: ['items', 'can-watch', worker],
    queryFn: async () =>
      (await fetchFunctionsCatalog()).some(
        ({ id }) => id.startsWith(`${worker}::`) && id.endsWith('::watch'),
      ),
    staleTime: 60_000,
  })
  return data === true
}

function Row({ title, more }: { title: string; more: string }) {
  return (
    <span className="flex max-w-64 min-w-0 flex-col">
      <span dir="auto" className="truncate">
        {title}
      </span>
      <span className="text-xs text-ink-faint">{more}</span>
    </span>
  )
}

/** From an item into a chat. Nothing is sent before the person sends it. */
export function ChatActions() {
  const { worker, answer } = useItemActions()
  const chats = useConversationsCtxOptional()
  const { links } = useChatCapabilities()
  const canWatch = useCanWatch(worker)
  const [said, setSaid] = useState<string | null>(null)
  if (!chats) return null
  const { item } = answer
  const url = webUrl(item.url)
  const { active, conversations } = chats
  const having = conversations.filter((chat) =>
    linkedItems(chat).some(({ id }) => id === item.id),
  )
  const here =
    links && url && active && !active.draft && !having.includes(active)
      ? active
      : null

  /** A new chat with the settings every new chat has, and its box filled. */
  const open = (text: string, withMaterial: boolean) => {
    const id = chats.createNew({ text, title: `${item.label} ${item.title}` })
    if (withMaterial)
      chats.setDraftAttachments(
        id,
        materialOf(answer).map((cite) => citeAttachment(cite)),
      )
    requestChatShown(id)
    requestAnimationFrame(() => requestComposerFocus())
  }
  const link = async (sessionId: string) => {
    setSaid(null)
    try {
      await linkItem(sessionId, url ?? '')
    } catch (error) {
      setSaid(`It wasn’t linked: ${linkErrorText(error)}`)
    }
  }
  return (
    <>
      {said ? (
        <span role="alert" className="text-xs text-alert">
          {said}
        </span>
      ) : null}
      <DropdownMenu>
        <DropdownMenuTrigger
          render={
            <IconButton label="Start or link a chat" size="xs">
              <MessageSquareText />
            </IconButton>
          }
        />
        <DropdownMenuContent align="end">
          <DropdownMenuItem onClick={() => open('', true)}>
            <MessageSquareText aria-hidden />
            <Row
              title="Start a chat"
              more="What it says goes along as quotes. You see them before you send."
            />
          </DropdownMenuItem>
          {canWatch && url && LIVE.has(item.state.category) ? (
            <DropdownMenuItem onClick={() => open(watchText(answer), false)}>
              <Eye aria-hidden />
              <Row
                title="Watch this for me"
                more={`A new chat is told what happens, until it is ${item.kind === 'issue' ? 'closed' : 'merged or closed'}. It starts when you send it.`}
              />
            </DropdownMenuItem>
          ) : null}
          {here ? (
            <DropdownMenuItem onClick={() => void link(here.id)}>
              <Link aria-hidden />
              <Row title="Link to the open chat" more={here.title} />
            </DropdownMenuItem>
          ) : null}
          {having.length > 0 ? (
            <Fragment>
              <DropdownMenuSeparator />
              {having.map((chat) => (
                <DropdownMenuItem
                  key={chat.id}
                  onClick={() => {
                    chats.select(chat.id)
                    requestChatShown(chat.id)
                  }}
                >
                  <MessageSquareText aria-hidden />
                  <Row title={chat.title} more="This chat has it linked." />
                </DropdownMenuItem>
              ))}
            </Fragment>
          ) : null}
        </DropdownMenuContent>
      </DropdownMenu>
    </>
  )
}
