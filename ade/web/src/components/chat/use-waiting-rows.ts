import { useMemo, useRef } from 'react'
import { useConnectionGone } from '@/lib/engine-return'
import {
  changeWaitingSend,
  editWaitingSend,
  removeWaitingSend,
  type StaysBecause,
  useWaitingSends,
  type WaitingSend,
  waitingSends,
} from '@/lib/waiting-sends'
import type { QueuedStripRow } from './QueuedStrip'
import {
  type QueuedEditPayload,
  samePayload,
  type useQueuedEdits,
} from './use-queued-edits'

type Edits = Pick<
  ReturnType<typeof useQueuedEdits>,
  'edit' | 'reserve' | 'release' | 'abandon'
>

const STAYS: Record<StaysBecause, string> = {
  wentOn: 'Somebody wrote here since. Send it?',
  unknown: 'Something may have happened here since. Send it?',
  behind: 'The one before it is back in the message box. Send it?',
  stopped: 'You pressed Stop. Send it?',
  edited: 'You were changing it. Send it?',
}

function noteOf(
  row: WaitingSend,
  first: WaitingSend,
  gone: boolean,
): NonNullable<QueuedStripRow['waits']> {
  if (row.going) return { note: 'Sending', canSend: false }
  if (gone)
    return { note: 'Goes out once the connection is back', canSend: false }
  if (row.editing) return { note: 'Being changed', canSend: false }
  if (row.stays) return { note: STAYS[row.stays], canSend: true }
  if (row.waitsForOther || first.stays || first.waitsForOther || first.editing)
    return { note: 'Waits for the one before it', canSend: true }
  return { note: 'Sending', canSend: false }
}

/**
 * The chat's messages that wait for the connection, as rows of the queue, and the message
 * box's edits for both: these are only in this page, all others are the harness's.
 */
export function useWaitingRows(
  conversationId: string,
  edits: Edits,
  /** The edit of one of these is over: what was kept of it for a reload can go. */
  onSettled: (id: string) => void,
) {
  const waiting = useWaitingSends(conversationId)
  const gone = useConnectionGone()
  const rows = useMemo<QueuedStripRow[]>(
    () =>
      waiting.map((row) => ({
        id: row.id,
        text: row.text,
        attachments: row.attachments,
        waits: noteOf(row, waiting[0], gone),
      })),
    [waiting, gone],
  )
  const forEdit = useMemo(
    () =>
      waiting
        .filter((row) => !row.going)
        .map(({ id, text, attachments }) => ({ id, text, attachments })),
    [waiting],
  )
  const { edit, reserve, release, abandon } = edits
  // As this view opened them: another one can change or send them meanwhile.
  const openedRef = useRef(new Map<string, QueuedEditPayload>())
  return useMemo(() => {
    const opened = openedRef.current
    const find = (id: string) =>
      waitingSends(conversationId).find((row) => row.id === id)
    return {
      rows,
      forEdit,
      has: (id: string) => find(id) !== undefined,
      edit: (id: string, payload: QueuedEditPayload | null) => {
        const isOurs = opened.delete(id) || find(id) !== undefined
        if (isOurs) onSettled(id)
        if (!isOurs) edit(id, payload)
        else if (!payload) removeWaitingSend(conversationId, id)
        // It went out meanwhile: the new words go to the message box.
        else if (!changeWaitingSend(conversationId, id, payload))
          abandon(id, payload, true, true)
      },
      reserve: (id: string) => {
        const row = find(id)
        if (!row) return reserve(id)
        opened.set(id, { text: row.text, attachments: row.attachments })
        return Promise.resolve(editWaitingSend(conversationId, id, true))
      },
      release: (id: string) => {
        if (opened.delete(id) || find(id)) {
          onSettled(id)
          editWaitingSend(conversationId, id, false)
        } else release(id)
      },
      abandon: (
        id: string,
        payload: QueuedEditPayload,
        delivered?: boolean,
        changed?: boolean,
      ) => {
        const original = opened.get(id) ?? find(id)
        opened.delete(id)
        if (!original) {
          abandon(id, payload, delivered, changed)
          return
        }
        onSettled(id)
        const isEmpty = !payload.text.trim() && payload.attachments.length === 0
        if (isEmpty || samePayload(original, payload))
          editWaitingSend(conversationId, id, false)
        else if (!changeWaitingSend(conversationId, id, payload, true))
          abandon(id, payload, true, true)
      },
    }
  }, [
    conversationId,
    rows,
    forEdit,
    edit,
    reserve,
    release,
    abandon,
    onSettled,
  ])
}
