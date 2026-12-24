import type { Attachment } from '@/types/chat'
import { type ComposerContent, lacks, standsIn } from './composer-lacks'
import type { MessageRecord, MessageStep, SentMessage } from './message-record'
import { draftWithPulledBack, filesWithPulledBack } from './stop-queued'

/**
 * Where the words and files of a sent message are once it came back: in the
 * composer, or gone out again with a later message. The part of
 * `changeMessages` that compares texts; see `message-record`.
 */

/** Its words came back: its arrival is news. */
export const isLate = (r: MessageRecord) =>
  Boolean(r.copy) && (r.state === 'unsure' || r.state === 'refused')

/** After a reload: where are the words the saved draft did not know about? */
export function compareWithDraft(
  records: readonly MessageRecord[],
  draft: ComposerContent,
): MessageStep {
  const coming: MessageRecord[] = []
  const arrivedAfterAll: { id: string; is: 'copy' }[] = []
  const settled = new Map<string, MessageRecord>()
  let left = draft
  for (const r of [...records].sort(longestFirst)) {
    if (!r.draftBehind) continue
    const { draftBehind, copy, ...known } = r
    if (r.sentWith) {
      settled.set(r.id, { ...known, copy })
      continue
    }
    const { missing, rest } = lacks(r, left)
    const isWhole = missing.text === '' && missing.attachments.length === 0
    const isThere = hasPartOf(r, left)
    if (isThere) left = rest
    settled.set(r.id, { ...known, ...(isWhole && { copy: true }) })
    if (r.state === 'received' || r.state === 'in-chat') {
      if (isThere) arrivedAfterAll.push({ id: r.id, is: 'copy' })
    } else if (!isWhole && (isThere || r.state !== 'unsure')) {
      coming.push(known)
    }
  }
  const next = records.map((r) => settled.get(r.id) ?? r)
  const inOrder = records.flatMap(
    (r) => coming.find((c) => c.id === r.id) ?? [],
  )
  return { ...comeBack(next, inOrder, draft, true), arrivedAfterAll }
}

export function howLate(
  r: MessageRecord,
  records: readonly MessageRecord[],
  late: readonly MessageRecord[],
  composer: ComposerContent,
): 'copy' | 'twice' | undefined {
  if (holdersOf(r, records).length > 0) return 'twice'
  if (hasPartOf(r, composer)) return 'copy'
  // An earlier one with the same words arrived late too, before this one.
  const before = records.some(
    (other) =>
      other.sentWith?.includes(r.id) &&
      (other.state === 'received' || other.state === 'in-chat') &&
      !late.some(({ id }) => id === other.id),
  )
  return before ? 'twice' : undefined
}

/** Whether the words of `r`, or one of its files, are in `content`. */
function hasPartOf(r: MessageRecord, content: ComposerContent): boolean {
  if (r.text.trim() !== '' && standsIn(r.text, content.text)) return true
  const { missing } = lacks(r, content)
  return missing.attachments.length < r.attachments.length
}

/** `r`, once the composer went out as `message`, with the copy of `r` if that
 *  still was in there. */
export function leavesWith(
  message: SentMessage,
  r: MessageRecord,
  records: readonly MessageRecord[],
): MessageRecord {
  if (!r.copy || holdersOf(r, records).length > 0) return r
  const attachments = isInComposer(r, records)
    ? withoutDeleted(r.attachments, lacks(r, message).missing.attachments)
    : r.attachments
  if (!hasPartOf(r, message)) return { ...r, attachments }
  return {
    ...r,
    attachments,
    sentWith: [...(r.sentWith ?? []), message.id],
  }
}

/**
 * The later messages that have the words of `r` now: on their way, or
 * arrived, or coming back themselves in this same step. One that came back
 * already does not count: its words are in the composer, or went on.
 */
function holdersOf(
  r: MessageRecord,
  records: readonly MessageRecord[],
  comingToo?: ReadonlySet<string>,
): MessageRecord[] {
  return records.flatMap((later) => {
    if (!r.sentWith?.includes(later.id)) return []
    const has =
      comingToo?.has(later.id) ||
      ['out', 'received', 'in-chat'].includes(later.state) ||
      (later.state === 'unsure' && !later.copy)
    if (has) return [later]
    // Sent on from there, with yet another message.
    return holdersOf(later, records, comingToo).filter((h) => hasPartOf(r, h))
  })
}

/** Its copy was put into the composer and did not leave it, or came back with
 *  the message it left with. Not when the person removed that one. */
const isInComposer = (r: MessageRecord, records: readonly MessageRecord[]) =>
  Boolean(r.copy) &&
  (!r.sentWith || records.some((later) => r.sentWith?.includes(later.id)))

/**
 * Put these into the composer, ahead of what is there, in the order they were
 * sent, each with only what is not somewhere else already: with a later
 * message its copy was sent with, or still in the composer.
 */
export function comeBack(
  records: readonly MessageRecord[],
  coming: readonly MessageRecord[],
  composer: ComposerContent,
  isOldDraft = false,
): Omit<MessageStep, 'arrivedAfterAll'> {
  const now = new Set(coming.map((r) => r.id))
  const others = records.filter((r) => !now.has(r.id))
  const all = [...others, ...coming]
  const parts = new Map<string, SentMessage & { lostFiles: string[] }>()
  // Whose copy is in the composer: two equal messages need their words twice.
  const claims = others.filter((r) => r.copy && !r.sentWith)
  for (const message of [...coming].sort(longestFirst)) {
    const holders = holdersOf(message, all, now)
    let part: Pick<SentMessage, 'text' | 'attachments'> = message
    for (const holder of holders) part = lacks(part, holder).missing
    if (message.copy || isOldDraft) {
      const { missing } = lacks(part, unclaimed(composer, message, claims))
      const isDeleted = holders.length === 0 && isInComposer(message, all)
      part = {
        text: missing.text,
        attachments: isDeleted
          ? withoutDeleted(missing.attachments, missing.attachments)
          : missing.attachments,
      }
      if (holders.length === 0) claims.push(message)
    }
    parts.set(message.id, {
      id: message.id,
      text: part.text,
      attachments: part.attachments.filter((a) => !isGone(a)),
      lostFiles: [
        ...(message.lostFiles ?? []),
        ...part.attachments.filter(isGone).map((a) => a.name),
      ],
    })
  }
  // A chip stands there once, whichever message brings it.
  const chips = new Set(composer.attachments.map((a) => a.id))
  const rows = coming.flatMap((r) => {
    const part = parts.get(r.id)
    if (!part) return []
    part.attachments = part.attachments.filter(({ id }) => !chips.has(id))
    for (const { id } of part.attachments) chips.add(id)
    return [part]
  })
  const adds = (r?: SentMessage) =>
    r !== undefined && (r.text !== '' || r.attachments.length > 0)
  return {
    records: [
      ...others,
      ...coming.map(({ sentWith, ...r }): MessageRecord => {
        const later = sentWith?.filter((id) => all.some((o) => o.id === id))
        return {
          ...r,
          ...(later?.length && { sentWith: later }),
          copy: true,
          ...(adds(parts.get(r.id)) && { draftBehind: true }),
        }
      }),
    ],
    ...(rows.some(adds) && {
      composer: {
        text: draftWithPulledBack(composer.text, rows),
        attachments: filesWithPulledBack(composer.attachments, rows),
      },
    }),
    returned: coming.flatMap((r) => {
      const part = parts.get(r.id)
      // A later message has all of it: nothing to say.
      if (!part || (!adds(part) && holdersOf(r, all, now).length > 0)) return []
      return [
        { id: r.id, sure: r.state !== 'unsure', lostFiles: part.lostFiles },
      ]
    }),
  }
}

const longestFirst = (a: MessageRecord, b: MessageRecord) =>
  b.text.length - a.text.length

/** What of the composer belongs to no other message. A message that `r` was
 *  sent with shares its words with it. A shorter one does not take its words
 *  out of the middle of `r`, but from beside it. */
function unclaimed(
  composer: ComposerContent,
  r: MessageRecord,
  claims: readonly MessageRecord[],
): ComposerContent {
  let left = composer
  const own = claims.filter((other) => !r.sentWith?.includes(other.id))
  for (const other of own.sort(longestFirst)) {
    const isShorter = other.text.length < r.text.length
    const beside = isShorter ? lacks({ ...r, attachments: [] }, left) : null
    if (beside?.missing.text === '') {
      const { rest } = lacks(other, { ...left, text: beside.rest.text })
      left = { ...rest, text: `${r.text}\n${rest.text}` }
    } else {
      left = lacks(other, left).rest
    }
  }
  return left
}

/** A file the person takes out of a draft is deleted from the store with it:
 *  from then on only its bytes bring it back. */
function withoutDeleted(
  files: readonly Attachment[],
  deleted: readonly Attachment[],
): Attachment[] {
  return files.map((file) => {
    if (!deleted.some((a) => a.id === file.id)) return file
    const { attachmentId, ...anew } = file
    return anew
  })
}

const isGone = (file: Attachment) => !file.file && !file.attachmentId
