import type { Attachment } from '@/types/chat'
import type { ComposerContent } from './composer-lacks'
import {
  comeBack,
  compareWithDraft,
  howLate,
  isLate,
  leavesWith,
} from './message-copies'

/**
 * What became of each message a person sent, until it stands in the chat, and
 * where its words are if they came back into the composer.
 *
 * `changeMessages` is the only place that decides what follows from an event:
 * the new records, and the composer with whatever belongs back into it.
 * Matched by the entry id the console predicts at the send
 * (`predictedUserEntryId`), which the harness uses for its queue and its
 * transcript alike. Which messages wait in the queue is not decided here:
 * `harness::status` is the truth for that. Pure; `message-record-store` holds
 * the records.
 */

/**
 * - `out`: the call is out, unanswered.
 * - `unsure`: nobody can tell whether it arrived; ask (`messagesToAsk`).
 * - `refused`: it did not arrive. It still can, late.
 * - `received`: the harness has it, in its queue or on its way to the chat.
 * - `in-chat`: it stands in the chat. Kept only for a message sent with it,
 *   and until the saved draft is without its words.
 * - `withdrawn`: taken out of the queue. It cannot arrive any more.
 */
export type SentState =
  | 'out'
  | 'unsure'
  | 'refused'
  | 'received'
  | 'in-chat'
  | 'withdrawn'

export interface MessageRecord {
  id: string
  /** As the person wrote it, without a side chat's quote. */
  text: string
  attachments: Attachment[]
  state: SentState
  /**
   * All of it was put into the composer, and is the person's since.
   */
  copy?: boolean
  /** The saved draft does not know yet that its words left the composer, or
   *  came back into it: a reload now would show the composer from before. */
  draftBehind?: boolean
  /** The later messages its copy, or part of it, was sent with. More than one
   *  when that one came back too, and the words went out again. */
  sentWith?: readonly string[]
  /** Names of files that did not outlive a reload. */
  lostFiles?: string[]
}

export type SentMessage = Pick<MessageRecord, 'id' | 'text' | 'attachments'>

export type MessageChange =
  /** Before the call. `fromComposer`: Enter, and the composer is empty now;
   *  false for what is sent past it, such as a question card's answer. A
   *  queued message that is edited is `removed`, and `sent` under a new id. */
  | { kind: 'sent'; message: SentMessage; fromComposer: boolean }
  /** Its files are stored now, by their chip's id. */
  | { kind: 'files-stored'; id: string; stored: ReadonlyMap<string, string> }
  /** The harness has these: the call's answer, or a reading of its queue. That
   *  a queue does not have a message says nothing, nor does a Stop that found
   *  nothing to take out (`kept`): it may still be on its way. */
  | { kind: 'received'; ids: readonly string[]; composer: ComposerContent }
  /** These stand in the chat. Entries the harness confirmed, never the row the
   *  console shows ahead of the answer: that has the same id. */
  | { kind: 'in-chat'; ids: readonly string[]; composer: ComposerContent }
  /** The call failed, and the harness was asked: it does not have the message
   *  (`sure`), or nobody can tell. */
  | { kind: 'not-sent'; id: string; sure: boolean; composer: ComposerContent }
  /** Taken out of the queue to go back into the composer; not `sure` when the
   *  answer to that is missing. */
  | {
      kind: 'taken-back'
      messages: readonly (SentMessage & { sure: boolean })[]
      composer: ComposerContent
    }
  /** The person removed it for good. */
  | { kind: 'removed'; id: string }
  /** The draft is saved as the composer holds it, also when nothing had to be
   *  written for that. Not for a save that began before the last `sent`. */
  | { kind: 'draft-saved' }
  /** The page was loaded anew, and this is the draft it found. Before anything
   *  else is reported: words that came back may be missing from an old draft,
   *  and words that were sent may still be in it. */
  | { kind: 'draft-loaded'; composer: ComposerContent }

export interface MessageStep {
  records: readonly MessageRecord[]
  /** What the composer holds now; absent = leave it alone. */
  composer?: { text: string; attachments: Attachment[] }
  /** The messages to say something about, also when the composer still held
   *  all of one: it was not sent, or (not `sure`) may have been. */
  returned: readonly { id: string; sure: boolean; lostFiles: string[] }[]
  /** Arrived after they were reported as not sent. `copy`: their words still
   *  stand in the composer, and sent again they go out twice. `twice`: they
   *  were sent again already. */
  arrivedAfterAll: readonly { id: string; is: 'copy' | 'twice' }[]
}

/** How many settled messages are kept, for what still arrives late. */
export const SETTLED_KEPT = 20
const RECEIVED_KEPT = 200

export function changeMessages(
  records: readonly MessageRecord[],
  change: MessageChange,
): MessageStep {
  const step = changed(records, change)
  return {
    returned: [],
    arrivedAfterAll: [],
    ...step,
    records: tidy(step.records),
  }
}

type Changed = Pick<MessageStep, 'records'> & Partial<MessageStep>

function changed(
  records: readonly MessageRecord[],
  change: MessageChange,
): Changed {
  switch (change.kind) {
    case 'sent': {
      const { message, fromComposer } = change
      const others = records.filter((r) => r.id !== message.id)
      return {
        records: [
          ...(fromComposer
            ? others.map((r) => leavesWith(message, r, others))
            : others),
          {
            ...message,
            state: 'out',
            ...(fromComposer && { draftBehind: true }),
          },
        ],
      }
    }
    case 'files-stored':
      return {
        records: update(records, [change.id], (r) => ({
          ...r,
          attachments: r.attachments.map((a) => ({
            ...a,
            attachmentId: change.stored.get(a.id) ?? a.attachmentId,
          })),
        })),
      }
    case 'received':
    case 'in-chat': {
      const { kind, ids, composer } = change
      const next = update(records, ids, (r) => arrived(r, kind))
      const late = records.filter((r) => ids.includes(r.id) && isLate(r))
      return {
        records: next,
        arrivedAfterAll: late.flatMap((r) => {
          const is = howLate(r, next, late, composer)
          return is ? [{ id: r.id, is }] : []
        }),
      }
    }
    case 'not-sent': {
      const { id, sure, composer } = change
      const record = records.find((r) => r.id === id)
      if (!record || !['out', 'unsure', 'refused'].includes(record.state)) {
        return { records }
      }
      const state = sure ? 'refused' : 'unsure'
      // Its words came back already, whatever the person did with them since.
      if (record.sentWith || record.copy) {
        return {
          records: update(records, [id], (r) =>
            r.state === state ? r : { ...r, state },
          ),
        }
      }
      return comeBack(records, [{ ...record, state }], composer)
    }
    case 'taken-back':
      return comeBack(
        records,
        change.messages.map(({ sure, ...message }) => ({
          ...message,
          // As it was sent: the queue does not name its files.
          ...records.find((r) => r.id === message.id),
          state: sure ? 'withdrawn' : 'unsure',
        })),
        change.composer,
      )
    case 'removed':
      return { records: records.filter((r) => r.id !== change.id) }
    case 'draft-saved':
      return {
        records: records.map((r) => {
          if (!r.draftBehind) return r
          const { draftBehind, ...saved } = r
          return saved
        }),
      }
    case 'draft-loaded':
      return compareWithDraft(records, change.composer)
  }
}

/** The call is out and unanswered. A Stop that leaves the queue where it is
 *  has to name these: they can arrive after it. */
export function messagesOnTheirWay(
  records: readonly MessageRecord[],
): MessageRecord[] {
  return records.filter((r) => r.state === 'out')
}

/** Ask the harness for these, once it can be reached, and answer with
 *  `received`, `in-chat` or `not-sent`. */
export function messagesToAsk(
  records: readonly MessageRecord[],
): MessageRecord[] {
  return records.filter((r) => r.state === 'unsure')
}

function arrived(
  r: MessageRecord,
  state: 'received' | 'in-chat',
): MessageRecord {
  // An older reading of the queue does not undo what is known since.
  const isOld =
    state === 'received' && (r.state === 'in-chat' || r.state === 'withdrawn')
  return isOld || r.state === state ? r : { ...r, state }
}

function update(
  records: readonly MessageRecord[],
  ids: readonly string[],
  change: (record: MessageRecord) => MessageRecord,
): MessageRecord[] {
  return records.map((r) => (ids.includes(r.id) ? change(r) : r))
}

/**
 * What is in the chat goes, unless it can still matter: to an earlier message
 * that was sent with it, to a later one that has its words and may arrive as
 * well, or because the saved draft still has them. Of what is settled the
 * last few stay. One the harness has can still be taken back, so many more
 * of those do.
 */
function tidy(records: readonly MessageRecord[]): readonly MessageRecord[] {
  const needed = new Set(records.flatMap((r) => r.sentWith ?? []))
  const open = new Set(
    records
      .filter((r) => ['out', 'unsure', 'refused'].includes(r.state))
      .map((r) => r.id),
  )
  const kept = records.filter(
    (r) =>
      r.state !== 'in-chat' ||
      r.draftBehind ||
      needed.has(r.id) ||
      r.sentWith?.some((id) => open.has(id)),
  )
  const oldest = (states: SentState[], stay: number) =>
    kept
      .filter((r) => states.includes(r.state) && !needed.has(r.id))
      .slice(0, -stay)
  const old = new Set([
    ...oldest(['refused', 'withdrawn'], SETTLED_KEPT),
    ...oldest(['received', 'in-chat'], RECEIVED_KEPT),
  ])
  return old.size === 0 ? kept : kept.filter((r) => !old.has(r))
}
