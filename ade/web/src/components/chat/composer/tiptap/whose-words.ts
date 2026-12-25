import { type TextRange, UNSPACED, WORD } from '@/lib/phrase-words'
import type { Dictated } from '@/lib/skill-phrases'

/**
 * Whose words a draft is made of: the person typed them, spoke them, or they
 * were put in. Kept by place in the draft's text, and carried on with every
 * change of it.
 */
export interface Owners {
  /** Not the person's words. */
  foreign: readonly TextRange[]
  /** What was put in, to know it again when an undo brings it back. */
  inserted: readonly string[]
  /** Dictated words the person hasn't changed by hand. */
  spoken: readonly Dictated[]
  /** What was dictated, to know it again too. */
  said: readonly Said[]
}

interface Said {
  text: string
  heard: string
}

export const ALL_TYPED: Owners = {
  foreign: [],
  inserted: [],
  spoken: [],
  said: [],
}

/** `start` to `oldEnd` of the old text became `start` to `newEnd`. */
export interface Change {
  start: number
  oldEnd: number
  newEnd: number
}

/** A paste or the like, an undo or redo, an IME, any other edit, dictation. */
export type ChangedBy = 'insert' | 'undo' | 'ime' | 'edit' | { heard?: string }

/** The one place where two texts differ. */
export function difference(before: string, after: string): Change {
  const most = Math.min(before.length, after.length)
  let start = 0
  while (start < most && before[start] === after[start]) start += 1
  let same = 0
  while (
    same < most - start &&
    before[before.length - 1 - same] === after[after.length - 1 - same]
  ) {
    same += 1
  }
  return {
    start,
    oldEnd: before.length - same,
    newEnd: after.length - same,
  }
}

/** Shorter pieces an undo brings back could be anybody's. */
const TELLING = 3
const isTelling = (piece: string) => piece.trim().length >= TELLING

/** What is left of `ranges` around a change, where it is now. */
function around<T extends TextRange>(
  ranges: readonly T[],
  { start, oldEnd, newEnd }: Change,
): T[] {
  const shift = newEnd - oldEnd
  return ranges
    .flatMap((range) => [
      { ...range, end: Math.min(range.end, start) },
      {
        ...range,
        start: Math.max(range.start, oldEnd) + shift,
        end: range.end + shift,
      },
    ])
    .filter((range) => range.end > range.start)
}

const isLetter = (char: string | undefined) =>
  char !== undefined && WORD.test(char) && !UNSPACED.test(char)

/** The words a change by hand went into: "aye" made "eye" is typed. */
function wordsTouched(
  text: string,
  { start, newEnd }: Change,
  removed: string,
): TextRange {
  const added = text.slice(start, newEnd)
  const joins =
    added === '' && isLetter(text[start - 1]) && isLetter(text[newEnd])
  let from = start
  let to = newEnd
  if (joins || isLetter(added[0]) || isLetter(removed[0])) {
    while (isLetter(text[from - 1])) from -= 1
  }
  if (joins || isLetter(added.at(-1)) || isLetter(removed.at(-1))) {
    while (isLetter(text[to])) to += 1
  }
  return { start: from, end: to }
}

/** The dictated pieces in words that came back, or were moved. */
function saidIn(added: string, said: readonly Said[]): Dictated[] {
  if (!isTelling(added)) return []
  return said.flatMap(({ text, heard }) => {
    const at = added.indexOf(text)
    if (at >= 0) return [{ start: at, end: at + text.length, heard }]
    return text.includes(added.trim())
      ? [{ start: 0, end: added.length, heard }]
      : []
  })
}

export function carryOn(
  old: Owners,
  before: string,
  text: string,
  change: Change,
  by: ChangedBy,
): Owners {
  const { start, oldEnd, newEnd } = change
  const added = text.slice(start, newEnd)
  const removed = before.slice(start, oldEnd)
  const gone = <T extends TextRange>(ranges: readonly T[]) =>
    ranges.filter((range) => range.start < oldEnd && range.end > start)
  const touched = gone(old.foreign).length > 0
  const inserted = [
    ...old.inserted,
    ...(by === 'insert' ? [added] : []),
    // An undo can bring it back.
    ...(touched ? [removed] : []),
  ].filter(isTelling)
  const said = [
    ...old.said,
    ...gone(old.spoken).map((piece) => ({
      text: before.slice(
        Math.max(piece.start, start),
        Math.min(piece.end, oldEnd),
      ),
      heard: piece.heard,
    })),
    ...(typeof by === 'object'
      ? [{ text: added, heard: by.heard ?? added }]
      : []),
  ].filter((piece) => isTelling(piece.text))

  let isForeign = by === 'insert'
  if (by === 'undo') {
    const piece = added.trim()
    isForeign =
      isTelling(piece) &&
      inserted.some((one) => one.includes(piece) || piece.includes(one.trim()))
  } else if (by === 'edit' && added.length > 1) {
    // Not typed letter by letter. An IME writes whole words, everything else
    // only moves what was there, so it stays what it was.
    isForeign = touched
  }

  const foreign = around(old.foreign, change)
  let spoken = around(old.spoken, change)
  if (isForeign) foreign.push({ start, end: newEnd })
  else if (typeof by === 'object') {
    spoken.push({ start, end: newEnd, heard: by.heard ?? added })
  } else {
    const typed = wordsTouched(text, change, removed)
    spoken = around(spoken, {
      start: typed.start,
      oldEnd: typed.end,
      newEnd: typed.end,
    })
    if (by !== 'ime' && added.length > 1) {
      for (const piece of saidIn(added, said)) {
        spoken.push({
          ...piece,
          start: piece.start + start,
          end: piece.end + start,
        })
      }
    }
  }
  return {
    foreign,
    inserted: [...new Set(inserted)],
    spoken,
    said: [
      ...new Map(
        said.map((piece) => [`${piece.text}\n${piece.heard}`, piece]),
      ).values(),
    ],
  }
}
