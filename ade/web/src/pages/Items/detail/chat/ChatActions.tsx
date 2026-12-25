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
import { listSkills } from '@/lib/backend/directory-prompts'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import { requestChatShown } from '@/lib/chat-requests'
import { useConversationsCtxOptional } from '@/lib/conversations-context'
import { fetchFunctionsCatalog } from '@/lib/functions-catalog'
import { getIiiClient } from '@/lib/iii-client'
import { linkErrorText, linkedItems, linkItem } from '@/lib/linked-items'
import type { ItemKind } from '../../types'
import { findAction } from '../allowed-actions'
import { useItemActions } from '../item-actions'
import { webUrl } from '../ServiceLink'
import { materialOf, WATCH_DAYS, watchText } from './material'
import { useOpenChat } from './use-open-chat'

const LIVE = new Set(['open', 'draft'])

/**
 * By the kind of an item, the functions that watch one, as workers name them:
 * for a worker that doesn't list `watch` among what can be done yet.
 */
const WATCHES: Record<ItemKind, RegExp> = {
  pull_request: /::(?:pr|mr|pull-request|merge-request)::watch$/,
  issue: /::issue::watch$/,
}

/**
 * Whether watching can work here: the item's worker tells a chat about news of
 * this kind, and the skill that takes them is installed.
 */
function useCanWatch(
  worker: string,
  kind: ItemKind,
  isListed: boolean,
): boolean {
  const { data } = useQuery({
    queryKey: ['items', 'can-watch', worker, kind, isListed],
    queryFn: async () => {
      const isTold =
        isListed ||
        (await fetchFunctionsCatalog()).some(
          ({ id }) => id.startsWith(`${worker}::`) && WATCHES[kind].test(id),
        )
      if (!isTold) return false
      const skills = await listSkills(await getIiiClient())
      return skills.some(({ id }) => id.split('/').at(-1) === 'babysit')
    },
    staleTime: 60_000,
    retry: false,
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
  const open = useOpenChat()
  const { links } = useChatCapabilities()
  const canWatch = useCanWatch(
    worker,
    answer.item.kind,
    findAction(answer.can, 'watch') !== undefined,
  )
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
          <DropdownMenuItem onClick={() => open?.('', materialOf(answer))}>
            <MessageSquareText aria-hidden />
            <Row
              title="Start a chat"
              more="What it says goes along as quotes. You see them before you send."
            />
          </DropdownMenuItem>
          {canWatch && url && LIVE.has(item.state.category) ? (
            <DropdownMenuItem onClick={() => open?.(watchText(answer), [])}>
              <Eye aria-hidden />
              <Row
                title="Watch this for me"
                more={`A new chat is told what happens, until it is ${item.kind === 'issue' ? 'closed' : 'merged or closed'}, for ${WATCH_DAYS} days at most. It starts when you send it.`}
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
