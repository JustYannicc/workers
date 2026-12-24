import { errorCode } from '@iii-dev/console-ui/format'
import { useEffect, useMemo, useRef } from 'react'
import type { ChatGrouping } from '@/hooks/use-chat-grouping'
import {
  type ChatGroup,
  type ChatGroupLook,
  chatGroupPlaces,
  chatGroupsOf,
} from '@/lib/chat-groups'
import { errText } from '@/lib/errors'
import { tellListFailure } from '@/lib/list-failure'
import { mintId } from '@/lib/session-id'
import { offerUndo } from '@/lib/undo-offers'
import type { Conversation } from '@/types/chat'

/** What the list does with groups, with a few seconds to take it back. */
export interface GroupActions {
  available: boolean
  /** Put a chat into a group; `error` when that didn't work. */
  join: (
    id: string,
    group: ChatGroup,
    keyboard?: boolean,
  ) => Promise<{ error?: unknown }>
  /** The same with a group that is new. */
  create: (
    id: string,
    look: ChatGroupLook,
    keyboard?: boolean,
  ) => Promise<{ error?: unknown }>
  leave: (id: string, keyboard?: boolean) => void
  /** `over`: the group as the person saw it when they began. */
  edit: (over: ChatGroup, look: ChatGroupLook) => Promise<{ error?: unknown }>
  move: (id: string, targetId: string, place: 'before' | 'after') => void
  ungroup: (group: ChatGroup, keyboard?: boolean) => void
  /** Every group there is, also one with only archived chats. */
  list: () => Promise<ChatGroup[]>
}

const chats = (count: number, done: string) =>
  count === 1 ? `Chat ${done}` : `${count} chats ${done}`

const isGone = (error: unknown) =>
  errorCode(error)?.toLowerCase().endsWith('not_found') === true

export function useGroupActions(
  grouping: ChatGrouping,
  conversations: readonly Conversation[],
): GroupActions {
  const latest = useRef(conversations)
  useEffect(() => {
    latest.current = conversations
  })

  return useMemo(() => {
    const known = () => chatGroupsOf(latest.current)
    const groupOf = (id: string) =>
      latest.current.find((c) => c.id === id)?.chatGroup

    /** Into the group as it is now; one that ended meanwhile comes back whole. */
    const bringInto = async (id: string, group: ChatGroup) => {
      if (known().some((other) => other.id === group.id)) {
        const result = await grouping.assign([id], group)
        if (!isGone(result.error)) return result
      }
      return grouping.save(group, [id])
    }
    /** Do it, offer the way back, and take the offer away if it fails. */
    const move = async (
      id: string,
      kind: string,
      done: string,
      focus: boolean | undefined,
      run: () => Promise<{ error?: unknown }>,
    ) => {
      tellListFailure(null)
      const before = groupOf(id)
      const takeBack = offerUndo({
        kind,
        focus,
        summary: (count) => chats(count, done),
        undo: () =>
          void (
            before ? bringInto(id, before) : grouping.assign([id], undefined)
          ).then(({ error }) => {
            if (error !== undefined)
              tellListFailure(`That could not be undone: ${errText(error)}`)
          }),
      })
      const result = await run()
      if (result.error !== undefined) takeBack()
      return result
    }

    const actions: GroupActions = {
      available: grouping.available,
      list: grouping.list,
      join: (id, group, keyboard) =>
        move(
          id,
          `join-group:${group.id}`,
          `added to “${group.name}”`,
          keyboard,
          () => bringInto(id, group),
        ),
      create: (id, look, keyboard) => {
        // A new group goes on top, as the engine would put it.
        const position = (known()[0]?.position ?? 1) - 1
        const group = { ...look, id: mintId('grp_'), position, revision: 0 }
        return move(
          id,
          `join-group:${group.id}`,
          `added to “${look.name}”`,
          keyboard,
          () => grouping.save(group, [id]),
        )
      },
      leave: (id, keyboard) =>
        void move(id, 'leave-group', 'taken out of the group', keyboard, () =>
          grouping.assign([id], undefined),
        ).then(({ error }) => {
          if (error !== undefined)
            tellListFailure(
              `The chat was not taken out of its group: ${errText(error)}`,
            )
        }),
      edit: (over, { name, icon, color }) => {
        const { id, position, revision } = over
        return grouping.save(
          {
            id,
            name,
            ...(icon ? { icon } : {}),
            ...(color ? { color } : {}),
            position,
            revision,
          },
          [],
          over,
        )
      },
      move: (id, targetId, place) => {
        tellListFailure(null)
        for (const { group, position } of chatGroupPlaces(
          known(),
          id,
          targetId,
          place,
        ))
          void grouping
            .save({ ...group, position }, [], group)
            .then(({ error }) => {
              if (error !== undefined)
                tellListFailure(
                  `“${group.name}” was not moved: ${errText(error)}`,
                )
            })
      },
      ungroup: (group, keyboard) => {
        tellListFailure(null)
        const removed = grouping.remove(group)
        const takeBack = offerUndo({
          kind: `ungroup:${group.id}`,
          focus: keyboard,
          summary: () => `“${group.name}” ungrouped`,
          // Whole: its members are known once it is gone.
          undo: () =>
            void removed.then(async ({ members, error }) => {
              if (error !== undefined || members.length === 0) return
              const back = await grouping.save(group, members)
              if (back.error !== undefined)
                tellListFailure(
                  `That could not be undone: ${errText(back.error)}`,
                )
            }),
        })
        void removed.then(({ error }) => {
          if (error === undefined) return
          takeBack()
          tellListFailure(
            `“${group.name}” was not ungrouped: ${errText(error)}`,
          )
        })
      },
    }
    return actions
  }, [grouping])
}
