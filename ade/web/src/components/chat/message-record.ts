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
   * Its words were put into the composer, and are the person's since. `check`:
   * the page was loaded anew, and they may be there or not.
   */
  copy?: 'composer' | 'check'
  /** The saved draft does not know yet that its words left the composer, or
   *  came back into it: a reload now would show the composer from before. */
  draftBehind?: boolean
  /** The later message its copy was sent with: that one has its words now. */
  sentWith?: string
  /** Names of files that did not outlive a reload. */
  lostFiles?: string[]
}

export type SentMessage = Pick<MessageRecord, 'id' | 'text' | 'attachments'>

export type MessageChange =
  /** Before the call. `fromComposer`: Enter, and the composer is empty now;
   *  false for what is sent past it, such as a question card's answer. A
   *  queued message that was edited is `sent` anew under its id. */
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
const RECEIVED_KEPT = 200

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
      return step([
        ...next,
        {
          ...message,
          state: 'out',
          ...(fromComposer && { draftBehind: true }),
        },
      ])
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
          if (holderOf(r, records)) return [{ id: r.id, is: 'twice' as const }]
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
      if (record.sentWith || record.copy === 'composer') {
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
    case 'removed': {
      // Whatever was sent with it follows it to where its own words went.
      const next = records.find((r) => r.id === change.id)?.sentWith
      return step(
        records
          .filter((r) => r.id !== change.id)
          .map(({ sentWith, ...r }) => {
            const now = sentWith === change.id ? next : sentWith
            return now ? { ...r, sentWith: now } : r
          }),
      )
    }
    case 'draft-saved':
      // After every pause in typing: nothing new, nobody to tell.
      if (!records.some((r) => r.draftBehind)) {
        return { records, returned: [], arrivedAfterAll: [] }
      }
      return step(records.map(({ draftBehind, ...r }) => r))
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
 * The later message that has the words of `r` now, sent with its copy: one
 * that is on its way, or arrived, or comes back itself if it did not. One
 * that came back already does not count: its words are in the composer, or
 * went on with yet another message.
 */
function holderOf(
  r: MessageRecord,
  records: readonly MessageRecord[],
  comingToo?: ReadonlySet<string>,
): MessageRecord | undefined {
  const later = records.find((other) => other.id === r.sentWith)
  if (!later) return undefined
  const has =
    comingToo?.has(later.id) ||
    ['out', 'received', 'in-chat'].includes(later.state) ||
    (later.state === 'unsure' && later.copy !== 'composer')
  return has ? later : holderOf(later, records, comingToo)
}

/**
 * Put these into the composer, ahead of what is there, in the order they were
 * sent, each with only what is not somewhere else already: with the later
 * message its copy was sent with, or still in the composer.
 */
function comeBack(
  records: readonly MessageRecord[],
  coming: readonly MessageRecord[],
  composer: ComposerContent,
): MessageStep {
  const now = new Set(coming.map((r) => r.id))
  const all = [...records.filter((r) => !now.has(r.id)), ...coming]
  // What of the composer no message has claimed yet: two equal ones need
  // their words twice. And what goes into it now.
  let unclaimed: ComposerContent = composer
  const added: Attachment[] = []
  const parts = new Map<string, SentMessage & { lostFiles: string[] }>()
  // The longest first, or a short one claims its words inside a longer one.
  for (const message of [...coming].sort(
    (a, b) => b.text.length - a.text.length,
  )) {
    const holder = holderOf(message, all, now)
    let part: Pick<SentMessage, 'text' | 'attachments'> = message
    if (holder) part = lacks(message, holder).missing
    if (message.copy) {
      const { missing, rest } = lacks(part, {
        text: unclaimed.text,
        attachments: [...unclaimed.attachments, ...(holder ? added : [])],
      })
      part = missing
      if (!holder) unclaimed = rest
    }
    const files = part.attachments.filter((a) => !isGone(a, message))
    added.push(...files)
    parts.set(message.id, {
      id: message.id,
      text: part.text,
      attachments: files.map((a) =>
        message.copy === 'composer' ? withoutOldId(a) : a,
      ),
      lostFiles: [
        ...(message.lostFiles ?? []),
        ...part.attachments
          .filter((a) => isGone(a, message))
          .map((a) => a.name),
      ],
    })
  }
  const rows = coming.flatMap((r) => parts.get(r.id) ?? [])
  const isEmpty = (r: SentMessage) =>
    r.text === '' && r.attachments.length === 0
  return {
    ...step([
      ...records.filter((r) => !now.has(r.id)),
      ...coming.map(
        (r): MessageRecord => ({
          ...r,
          copy: 'composer',
          draftBehind: true,
        }),
      ),
    ]),
    ...(rows.some((r) => !isEmpty(r)) && {
      composer: {
        text: draftWithPulledBack(composer.text, rows),
        attachments: filesWithPulledBack(composer.attachments, rows),
      },
    }),
    returned: coming.flatMap((r) => {
      const part = parts.get(r.id)
      // A later message has all of it: nothing to say.
      if (!part || (isEmpty(part) && holderOf(r, all, now))) return []
      return [
        { id: r.id, sure: r.state !== 'unsure', lostFiles: part.lostFiles },
      ]
    }),
  }
}

/**
 * A file the person took out of a draft was deleted from the store with it:
 * only its bytes bring it back. Not so after a reload, when nobody can say
 * whether the draft ever had it (`check`).
 */
const isGone = (file: Attachment, { copy }: MessageRecord) =>
  copy === 'composer' && !file.file

function withoutOldId(file: Attachment): Attachment {
  const { attachmentId, ...anew } = file
  return anew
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

/**
 * What is in the chat goes, unless an earlier message was sent with it, or
 * the saved draft still has its words. Of what is settled the last few stay.
 * One the harness has can still be taken back, so many more of those do.
 */
function tidy(records: readonly MessageRecord[]): readonly MessageRecord[] {
  const needed = new Set(records.map((r) => r.sentWith))
  const kept = records.filter(
    (r) => r.state !== 'in-chat' || r.draftBehind || needed.has(r.id),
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
