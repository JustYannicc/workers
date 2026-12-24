import type { Attachment } from '@/types/chat'
import { type ComposerContent, lacks, standsIn } from './composer-lacks'
import type { MessageRecord, MessageStep, SentMessage } from './message-record'
import { draftWithPulledBack, filesWithPulledBack } from './stop-queued'

/**
 * Where the words and files of a sent message are once it came back: in the
 * composer, or gone out again with a later message. The part of
 * `changeMessages` that compares texts; see `message-record`.
 */

type Copy = NonNullable<MessageRecord['copy']>
type Part = Pick<SentMessage, 'text' | 'attachments'>

const NOTHING: Copy = { words: false, files: [] }

/** Whether anything of `r` is in the composer on its own account. */
const isBack = ({ copy }: MessageRecord) =>
  copy !== undefined && (copy.words || copy.files.length > 0)

/** That part of `r`. */
const partBack = ({ copy = NOTHING, ...r }: MessageRecord): Part => ({
  text: copy.words ? r.text : '',
  attachments: r.attachments.filter((a) => copy.files.includes(a.id)),
})

/** Its words came back: its arrival is news. */
export const isLate = (r: MessageRecord) =>
  Boolean(r.copy || r.sentWith) &&
  (r.state === 'unsure' || r.state === 'refused')

/** After a reload: where are the words the saved draft did not know about? */
export function compareWithDraft(
  records: readonly MessageRecord[],
  draft: ComposerContent,
): MessageStep {
  const coming: MessageRecord[] = []
  const arrivedAfterAll: { id: string; is: 'copy' }[] = []
  const settled = new Map<string, MessageRecord>()
  const inOrder = [...records].sort(longestFirst)
  let left = draft
  for (const r of inOrder) {
    if (isBack(r) && !r.draftBehind) left = lacks(partBack(r), left).rest
  }
  for (const r of inOrder) {
    if (!r.draftBehind) continue
    const { draftBehind, copy, ...known } = r
    const part = copy ? partBack(r) : r
    const { missing, rest } = lacks(part, left)
    const isWhole = missing.text === '' && missing.attachments.length === 0
    const isThere = hasPartOf(part, left)
    if (isThere) left = rest
    settled.set(r.id, { ...known, ...(isWhole && { copy: copyOf(part) }) })
    if (r.state === 'received' || r.state === 'in-chat') {
      if (isThere) arrivedAfterAll.push({ id: r.id, is: 'copy' })
    } else if (!isWhole && (isThere || r.state !== 'unsure')) {
      coming.push(known)
    }
  }
  const next = records.map((r) => settled.get(r.id) ?? r)
  const asSent = records.flatMap((r) => coming.find((c) => c.id === r.id) ?? [])
  return { ...comeBack(next, asSent, draft, true), arrivedAfterAll }
}

const copyOf = (part: Part): Copy => ({
  words: part.text.trim() !== '',
  files: part.attachments.map((a) => a.id),
})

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

/** Whether the words of `part`, or one of its files, are in `content`. */
function hasPartOf(part: Part, content: ComposerContent): boolean {
  if (part.text.trim() !== '' && standsIn(part.text, content.text)) return true
  const { missing } = lacks(part, content)
  return missing.attachments.length < part.attachments.length
}

/** The composer went out as `message` and is empty now: with whatever came
 *  back and still stood in it. */
export function leaveWith(
  message: SentMessage,
  records: readonly MessageRecord[],
): MessageRecord[] {
  const linked = new Set<string>()
  const deleted: Attachment[] = []
  // Two equal ones came back, and one was deleted: only one goes out.
  let left: ComposerContent = message
  for (const r of records.filter(isBack).sort(longestFirst)) {
    const { missing, rest } = lacks(partBack(r), left)
    deleted.push(...missing.attachments)
    if (!hasPartOf(partBack(r), left)) continue
    linked.add(r.id)
    left = rest
  }
  return records.map((r) => {
    const isCarried = carriersOf(r, records).length > 0
    if (!isBack(r) && !isCarried) return r
    const isIn = linked.has(r.id) || (isCarried && hasPartOf(r, message))
    return {
      ...r,
      attachments: withoutDeleted(r.attachments, deleted),
      copy: NOTHING,
      ...(isIn && { sentWith: [...(r.sentWith ?? []), message.id] }),
    }
  })
}

/** The person removed it for good. What of it was in the composer stays, and
 *  belongs to the message whose words it had. */
export function removeFrom(
  records: readonly MessageRecord[],
  id: string,
): MessageRecord[] {
  const gone = records.find((r) => r.id === id)
  const others = records.filter((r) => r.id !== id)
  const heir = others.filter((r) => r.sentWith?.includes(id)).at(-1)
  if (!gone || !heir || !isBack(gone)) return others
  const { missing } = lacks(heir, partBack(gone))
  const files = heir.attachments.filter((a) => !missing.attachments.includes(a))
  const isThere = missing.text === ''
  const copy = {
    words: isThere || Boolean(heir.copy?.words),
    files: [...(heir.copy?.files ?? []), ...files.map((a) => a.id)],
  }
  return others.map((r) => (r === heir ? { ...r, copy } : r))
}

/** The later messages that have words of `r` now: on their way, or arrived,
 *  or coming back themselves in this same step. */
function holdersOf(
  r: MessageRecord,
  records: readonly MessageRecord[],
  comingToo?: ReadonlySet<string>,
): MessageRecord[] {
  return records.filter(
    (later) =>
      r.sentWith?.includes(later.id) &&
      (comingToo?.has(later.id) ||
        ['out', 'received', 'in-chat'].includes(later.state) ||
        (later.state === 'unsure' && !later.copy)),
  )
}

/** The later messages that came back into the composer with words of `r`. */
function carriersOf(
  r: MessageRecord,
  records: readonly MessageRecord[],
): MessageRecord[] {
  if (!r.sentWith) return []
  return records.filter((o) => r.sentWith?.includes(o.id) && isBack(o))
}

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
  const copies = new Map<string, Copy>()
  // What stands in the composer for whom: two equal messages need their words
  // twice.
  const claims = others.filter(isBack)
  for (const message of [...coming].sort(longestFirst)) {
    let part: Part = message
    for (const holder of holdersOf(message, all, now)) {
      part = lacks(part, holder).missing
    }
    let missing = part
    let own = part
    if (message.copy || isOldDraft) {
      missing = lacks(part, unclaimed(composer, message, claims)).missing
      const carriers = carriersOf(message, others)
      for (const carrier of carriers) {
        own = lacks(own, partBack(carrier)).missing
      }
      const wereThere = [message, ...carriers].flatMap(
        (r) => r.copy?.files ?? [],
      )
      missing = {
        text: missing.text,
        attachments: withoutDeleted(
          missing.attachments,
          missing.attachments.filter((a) => wereThere.includes(a.id)),
        ),
      }
    }
    const ids = [...own.attachments, ...missing.attachments].map((a) => a.id)
    const copy = {
      words: (own.text || missing.text).trim() !== '',
      files: [...new Set(ids)],
    }
    copies.set(message.id, copy)
    claims.push({ ...message, copy })
    parts.set(message.id, {
      id: message.id,
      text: missing.text,
      attachments: missing.attachments.filter((a) => !isGone(a)),
      lostFiles: [
        ...(message.lostFiles ?? []),
        ...missing.attachments.filter(isGone).map((a) => a.name),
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
  const adds = (r?: Part) =>
    r !== undefined && (r.text !== '' || r.attachments.length > 0)
  return {
    records: [
      ...others,
      ...coming.map(
        (r): MessageRecord => ({
          ...r,
          copy: copies.get(r.id),
          ...(adds(parts.get(r.id)) && { draftBehind: true }),
        }),
      ),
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
    const part = partBack(other)
    const isShorter = part.text.length < r.text.length
    const beside = isShorter ? lacks({ ...r, attachments: [] }, left) : null
    if (beside?.missing.text === '') {
      const { rest } = lacks(part, { ...left, text: beside.rest.text })
      left = { ...rest, text: `${r.text}\n${rest.text}` }
    } else {
      left = lacks(part, left).rest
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
