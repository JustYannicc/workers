import type { Attachment } from '@/types/chat'
import { type ComposerContent, lacks, standsIn } from './composer-lacks'
import { draftWithPulledBack, filesWithPulledBack } from './stop-queued'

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
 * - `in-chat`: it stands in the chat. Kept only for a message sent with it.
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
   * Its words were put into the composer, and are the person's since. `new`:
   * the draft that holds them is not saved yet. `check`: the page was loaded
   * anew before it was, so they may be missing.
   */
  copy?: 'new' | 'saved' | 'check'
  /** The later message its copy was sent with: that one has its words now. */
  sentWith?: string
  /** Names of files that did not outlive a reload. */
  lostFiles?: string[]
}

export type SentMessage = Pick<MessageRecord, 'id' | 'text' | 'attachments'>

export type MessageChange =
  /** Before the call. `fromComposer`: Enter, and the composer is empty now;
   *  false for what is sent past it, such as a question card's answer. */
  | { kind: 'sent'; message: SentMessage; fromComposer: boolean }
  /** Its files are stored now, by their chip's id. */
  | { kind: 'files-stored'; id: string; stored: ReadonlyMap<string, string> }
  /** The harness has these: the call's answer, or a reading of its queue. That
   *  a queue does NOT have a message says nothing, nor that nothing was found
   *  to take out of it: it may be on its way. */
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
  /** The draft was saved as the composer holds it. */
  | { kind: 'draft-saved' }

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

export function changeMessages(
  records: readonly MessageRecord[],
  change: MessageChange,
): MessageStep {
  switch (change.kind) {
    case 'sent': {
      const { message, fromComposer } = change
      const next = records
        .filter((r) => r.id !== message.id)
        .map((r) =>
          fromComposer && r.copy && !r.sentWith && leftWith(r, message)
            ? { ...r, sentWith: message.id }
            : r,
        )
      return step([...next, { ...message, state: 'out' }])
    }
    case 'files-stored':
      return step(
        update(records, [change.id], (r) => ({
          ...r,
          attachments: r.attachments.map((a) => ({
            ...a,
            attachmentId: change.stored.get(a.id) ?? a.attachmentId,
          })),
        })),
      )
    case 'received':
    case 'in-chat': {
      const { kind, ids, composer } = change
      const late = records.filter(
        (r) =>
          ids.includes(r.id) &&
          (r.copy || r.sentWith) &&
          (r.state === 'unsure' || r.state === 'refused'),
      )
      return {
        ...step(
          update(records, ids, (r) =>
            r.state === 'withdrawn' && kind === 'received'
              ? r
              : { ...r, state: kind },
          ),
        ),
        arrivedAfterAll: late.flatMap((r) => {
          if (r.sentWith) return [{ id: r.id, is: 'twice' as const }]
          return leftWith(r, composer)
            ? [{ id: r.id, is: 'copy' as const }]
            : []
        }),
      }
    }
    case 'not-sent': {
      const { id, sure, composer } = change
      const record = records.find((r) => r.id === id)
      if (!record || !['out', 'unsure', 'refused'].includes(record.state)) {
        return step(records)
      }
      const state = sure ? 'refused' : 'unsure'
      // Its words came back already, whatever the person did with them since.
      if (record.sentWith || (record.copy && record.copy !== 'check')) {
        return step(update(records, [id], (r) => ({ ...r, state })))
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
      return step(
        records
          .filter((r) => r.id !== change.id)
          // Whose words it had is left with nothing: they come back whole.
          .map(({ sentWith, copy, ...r }) =>
            sentWith === change.id
              ? r
              : { ...r, ...(copy && { copy }), ...(sentWith && { sentWith }) },
          ),
      )
    case 'draft-saved':
      return step(
        records.map((r) => (r.copy === 'new' ? { ...r, copy: 'saved' } : r)),
      )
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

/** Whether the words, or with no words a file, of `r` are in `content`. */
function leftWith(r: MessageRecord, content: ComposerContent): boolean {
  if (r.text.trim() !== '') return standsIn(r.text, content.text)
  const { missing } = lacks(r, content)
  return missing.attachments.length < r.attachments.length
}

/**
 * Put these into the composer, ahead of what is there, in the order they were
 * sent, each with only what is not somewhere else already: in its copy, or in
 * the later message that copy was sent with.
 */
function comeBack(
  records: readonly MessageRecord[],
  coming: readonly MessageRecord[],
  composer: ComposerContent,
): MessageStep {
  const now = new Set(coming.map((r) => r.id))
  const known = new Map([...records, ...coming].map((r) => [r.id, r]))
  const lastWith = (r: MessageRecord): MessageRecord | undefined => {
    const later = r.sentWith ? known.get(r.sentWith) : undefined
    return later && (lastWith(later) ?? later)
  }
  let there: ComposerContent = composer
  const returned: MessageStep['returned'][number][] = []
  const rows: SentMessage[] = []
  const back = coming.map((message): MessageRecord => {
    const { id, state } = message
    const later = lastWith(message)
    // The later one still has them: on its way, in the queue or in the chat,
    // or coming back right now itself.
    const held = later && (!later.copy || now.has(later.id))
    let missing: Pick<SentMessage, 'text' | 'attachments'> = message
    if (held) missing = lacks(message, later).missing
    else if (message.copy || later) {
      const found = lacks(message, there)
      missing = found.missing
      there = found.rest
    }
    // What the person took out of a draft was deleted from the store too.
    const files = missing === message ? message.attachments : renew(missing)
    const gone = missing.attachments.filter(
      (a) => !files.some((b) => b.id === a.id),
    )
    const empty = missing.text === '' && missing.attachments.length === 0
    rows.push({ id, text: missing.text, attachments: files })
    if (!(held && empty)) {
      returned.push({
        id,
        sure: state !== 'unsure',
        lostFiles: [...(message.lostFiles ?? []), ...gone.map((a) => a.name)],
      })
    }
    const { sentWith, ...rest } = message
    return held ? message : { ...rest, copy: 'new' }
  })
  const adds = rows.some((r) => r.text !== '' || r.attachments.length > 0)
  return {
    ...step([...records.filter((r) => !now.has(r.id)), ...back]),
    ...(adds && {
      composer: {
        text: draftWithPulledBack(composer.text, rows),
        attachments: filesWithPulledBack(composer.attachments, rows),
      },
    }),
    returned,
  }
}

function renew({ attachments }: Pick<SentMessage, 'attachments'>) {
  return attachments
    .filter((a) => a.file)
    .map(({ attachmentId, ...a }): Attachment => a)
}

function update(
  records: readonly MessageRecord[],
  ids: readonly string[],
  change: (record: MessageRecord) => MessageRecord,
): MessageRecord[] {
  return records.map((r) => (ids.includes(r.id) ? change(r) : r))
}

function step(records: readonly MessageRecord[]): MessageStep {
  return { records: tidy(records), returned: [], arrivedAfterAll: [] }
}

/** What is in the chat goes, unless an earlier message was sent with it; of
 *  what else is settled the last few stay. */
function tidy(records: readonly MessageRecord[]): readonly MessageRecord[] {
  const needed = new Set(records.map((r) => r.sentWith))
  const kept = records.filter((r) => r.state !== 'in-chat' || needed.has(r.id))
  const settled = kept.filter(
    (r) =>
      ['refused', 'received', 'withdrawn'].includes(r.state) &&
      !needed.has(r.id),
  )
  const old = new Set(settled.slice(0, -SETTLED_KEPT))
  return kept.filter((r) => !old.has(r))
}
