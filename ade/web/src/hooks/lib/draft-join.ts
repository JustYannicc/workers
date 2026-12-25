/**
 * One draft out of what two browser windows wrote. Words are kept twice rather
 * than lost, and what one window wrote over knowingly does not come back.
 */

import {
  draftWithPulledBack,
  missingFromComposer,
} from '@/components/chat/stop-queued'
import type { Attachment } from '@/types/chat'
import type { SavedDraft } from '../use-conversations'

/** A file the session already stores, as a message to another window carries it. */
export type StoredFile = Pick<Attachment, 'id' | 'name' | 'size' | 'type'> & {
  attachmentId: string
}

/** What one window wrote in a draft, as it is told to another. */
export interface UnsavedDraft {
  /** Absent while the words are as they were. */
  text?: string
  /** Absent while the files are as they were. */
  files?: StoredFile[]
  /**
   * What this was written over: the draft as the window first read it, what
   * it saved last, and any save since whose answer has not come.
   */
  bases?: SavedDraft[]
  /** In the session already, unless somebody saved over it since. */
  saved?: true
  /**
   * The whole draft as that window shows it, what nobody touched included:
   * all there is to go by when the session can't be read.
   */
  seen?: Draft
}

export interface Draft {
  text: string
  files: StoredFile[]
}

export const storedFiles = (chips: readonly Attachment[]): StoredFile[] =>
  chips.flatMap(({ id, name, size, type, attachmentId }) =>
    attachmentId ? [{ id, name, size, type, attachmentId }] : [],
  )
export const idsOf = (files: readonly StoredFile[]) =>
  files.map((f) => f.attachmentId)
export const sameIds = (one: readonly string[], other: readonly string[]) =>
  one.length === other.length && one.every((id) => other.includes(id))
const textsOf = (bases: readonly SavedDraft[] = []) =>
  bases.map((base) => base.text)
export const filesOf = (bases: readonly SavedDraft[] = []) =>
  bases.flatMap(({ attachmentIds }) => (attachmentIds ? [attachmentIds] : []))

/** Whether `part` already stands in `text`, as whole words. */
const holds = (text: string, part: string) =>
  missingFromComposer({ id: '', text: part, attachments: [] }, text, []) ===
  null

/**
 * `mine` put over `there`: simply the next version where it was written over
 * exactly that, both otherwise. The same words are never there twice. What
 * comes from another window goes ahead (`first`), as a message does that
 * returns to the composer.
 */
export function joinDrafts(
  there: Draft,
  mine: UnsavedDraft,
  first = false,
): Draft {
  const bases = mine.bases ?? []
  const join = (words: string) => {
    if (textsOf(bases).includes(there.text) || holds(words, there.text))
      return words
    if (holds(there.text, words)) return there.text
    const [ahead, after] = first ? [words, there.text] : [there.text, words]
    return draftWithPulledBack(after, [{ id: 'ahead', text: ahead }])
  }
  const text = mine.text === undefined ? there.text : join(mine.text)
  if (!mine.files) return { text, files: there.files }
  const kept = new Set(idsOf(mine.files))
  // Known before and not in `mine` any more: taken out, or sent.
  const known = filesOf(bases).flat()
  const gone = new Set(known.filter((id) => !kept.has(id)))
  const others = there.files.filter(
    ({ attachmentId }) => !kept.has(attachmentId) && !gone.has(attachmentId),
  )
  return { text, files: [...others, ...mine.files] }
}

/** The whole draft as `written` leaves it, as far as it says. */
export const wholeOf = (written: UnsavedDraft): Draft =>
  written.seen ?? { text: written.text ?? '', files: written.files ?? [] }

/** What two windows wrote as one, before the session had a say. */
export function mergeWritten(
  one: UnsavedDraft | null,
  other: UnsavedDraft | null,
): UnsavedDraft | null {
  if (!one || !other) return one ?? other
  const seen = joinDrafts(wholeOf(one), other)
  const has = (part: 'text' | 'files') =>
    one[part] !== undefined || other[part] !== undefined
  return {
    ...(has('text') ? { text: seen.text } : {}),
    ...(has('files') ? { files: seen.files } : {}),
    bases: [...(one.bases ?? []), ...(other.bases ?? [])],
    seen,
  }
}

/**
 * Two windows saved the same draft, one over the other: which of both still
 * has something to add to what the session holds (`there`)?
 */
function stillToAdd<T>(
  there: T,
  mine: T | undefined,
  mineOver: readonly T[],
  theirs: T | undefined,
  theirsOver: readonly T[],
  same: (one: T, other: T) => boolean,
): { mine: boolean; theirs: boolean } {
  const among = (one: T, others: readonly T[]) =>
    others.some((other) => same(one, other))
  return {
    // Unless they wrote over exactly this.
    mine: mine !== undefined && !among(mine, theirsOver),
    // Only if this window saved over it without knowing. Otherwise the
    // session has it, or has moved on since: the message was sent.
    theirs:
      theirs !== undefined &&
      mine !== undefined &&
      same(there, mine) &&
      !among(theirs, mineOver),
  }
}

/**
 * Of words that are saved already, those that count beside what the session
 * holds now; what is not saved always does. Without another window's words
 * to compare with, this window's own count too.
 */
export function relevantDrafts(
  there: Draft,
  theirs: UnsavedDraft | undefined,
  mine: UnsavedDraft | null,
) {
  if (!theirs) return [undefined, mine] as const
  const text = stillToAdd(
    there.text,
    mine?.text,
    textsOf(mine?.bases),
    theirs.text,
    textsOf(theirs.bases),
    (one, other) => one === other,
  )
  const files = stillToAdd(
    idsOf(there.files),
    mine?.files && idsOf(mine.files),
    filesOf(mine?.bases),
    theirs.files && idsOf(theirs.files),
    filesOf(theirs.bases),
    sameIds,
  )
  const pick = (draft: UnsavedDraft, who: 'mine' | 'theirs') =>
    draft.saved
      ? {
          text: text[who] ? draft.text : undefined,
          files: files[who] ? draft.files : undefined,
          bases: draft.bases,
        }
      : draft
  return [pick(theirs, 'theirs'), mine && pick(mine, 'mine')] as const
}
