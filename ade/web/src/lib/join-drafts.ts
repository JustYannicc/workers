import type { Attachment } from '@/types/chat'
import { isDraftIn } from './unsent-elsewhere'

/** What a composer holds: a file may stand at a place in the words. */
export interface JoinedDraft {
  text: string
  files: Attachment[]
}

const holds = (text: string, part: string) =>
  isDraftIn({ text: part, files: [] }, { text, files: [] })

type Place = (offset: number) => number | undefined
const same: Place = (offset) => offset
const nowhere: Place = () => undefined

/**
 * One text out of what both browsers made of `before`: what is `here`, and
 * what is `there`. Nothing that was written is left out; theirs comes first.
 * With it where a place of each of them is in the text that comes out.
 */
function joinTexts(
  before: string,
  here: string,
  there: string,
): { text: string; isOurs?: true; ofHere: Place; ofThere: Place } {
  const ours = {
    text: here,
    isOurs: true as const,
    ofHere: same,
    ofThere: here.startsWith(there) ? same : nowhere,
  }
  const theirs = {
    text: there,
    ofHere: there.startsWith(here) ? same : nowhere,
    ofThere: same,
  }
  // Emptied there, or never known there: no telling, so it stays.
  if (!there.trim()) return ours
  if (here === before || holds(there, here)) return theirs
  if (there === before || holds(here, there)) return ours
  // Only the end typed here is new.
  if (before.trim() && here.startsWith(before))
    return {
      text: there + here.slice(before.length),
      ofHere: (offset) =>
        offset < before.length
          ? undefined
          : offset - before.length + there.length,
      ofThere: same,
    }
  return {
    text: `${there}\n\n${here}`,
    ofHere: (offset) => offset + there.length + 2,
    ofThere: same,
  }
}

/**
 * The files of both. `before` holds the ids of the stored ones that both had;
 * what was taken out here since stays out, and what was attached here, stored
 * yet or not, stays in.
 */
function joinFiles(
  before: readonly string[],
  here: readonly Attachment[],
  there: readonly Attachment[],
): { ofHere: readonly Attachment[]; ofThere: readonly Attachment[] } {
  const idsHere = new Set(here.map((a) => a.attachmentId))
  const idsThere = new Set(there.map((a) => a.attachmentId))
  return {
    ofThere: there.filter(
      ({ attachmentId: id }) => !id || idsHere.has(id) || !before.includes(id),
    ),
    ofHere: here.filter(
      ({ attachmentId: id }) =>
        !id || (!before.includes(id) && !idsThere.has(id)),
    ),
  }
}

export function joinDrafts(
  before: { text: string; files: readonly string[] },
  here: { text: string; files: readonly Attachment[] },
  there: { text: string; files: readonly Attachment[] },
): JoinedDraft {
  const texts = joinTexts(before.text, here.text, there.text)
  const files = joinFiles(before.files, here.files, there.files)
  const at = (a: Attachment | undefined, place: Place) =>
    a?.offset === undefined ? undefined : place(a.offset)
  const placed = (a: Attachment, offset: number | undefined) =>
    offset === a.offset ? a : { ...a, offset }
  const idsHere = new Map(here.files.map((a) => [a.attachmentId, a]))
  return {
    text: texts.text,
    files: [
      // One that both have stands where it does in the text that is kept.
      ...files.ofThere.map((a) => {
        const own = a.attachmentId ? idsHere.get(a.attachmentId) : undefined
        const [ours, theirs] = [at(own, texts.ofHere), at(a, texts.ofThere)]
        return placed(a, texts.isOurs && own ? ours : (theirs ?? ours))
      }),
      ...files.ofHere.map((a) => placed(a, at(a, texts.ofHere))),
    ],
  }
}
