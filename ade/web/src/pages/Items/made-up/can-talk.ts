import type { Item, ItemAction, Talk, TalkReply } from '../types'
import { me } from './basics.ts'
import { act, need, oneOf, PULL } from './can.ts'
import type { Detail } from './details.ts'

const own = (
  id: string,
  { id: comment_id, body }: Talk | TalkReply,
): ItemAction[] => [
  act(
    'edit',
    'made-up::comment::edit',
    { id, comment_id, was: body?.value },
    {
      needs: [need('body', 'Comment', true)],
    },
  ),
  act(
    'delete',
    'made-up::comment::delete',
    { id, comment_id, was: body?.value },
    { asks: true },
  ),
]

/** An entry of the conversation, with what can be done with it. */
export function withCan(item: Item, detail: Detail, entry: Talk): Talk {
  if (detail.archived) return entry
  const { id } = item
  const isMine = (who: TalkReply['who']) => who?.id === me[item.host].id
  if (entry.kind === 'thread')
    return {
      ...entry,
      replies: entry.replies?.map((one) =>
        isMine(one.who) ? { ...one, can: own(id, one) } : one,
      ),
      can: [
        act(
          'comment',
          `${PULL}::reply`,
          { id, thread_id: entry.id },
          {
            needs: [need('body', 'Answer', true)],
          },
        ),
        act('resolve', `${PULL}::resolve`, {
          id,
          thread_id: entry.id,
          resolved: !entry.resolved,
        }),
        ...(isMine(entry.who) ? own(id, entry) : []),
      ],
    }
  if (entry.kind !== 'comment') return entry
  return {
    ...entry,
    can: [
      act(
        'react',
        'made-up::comment::react',
        { id, comment_id: entry.id },
        {
          ...oneOf('reaction', 'Reaction', true, [
            { id: 'thumbs_up', name: '👍' },
            { id: 'heart', name: '❤️' },
            { id: 'eyes', name: '👀' },
          ]),
        },
      ),
      ...(isMine(entry.who) ? own(id, entry) : []),
    ],
  }
}

/** The tick of a file. */
export const viewFile = (id: string, path: string): ItemAction =>
  act(
    'view_file',
    `${PULL}::view-file`,
    { id, path },
    {
      needs: [need('viewed', 'Seen', true, 'boolean')],
    },
  )
