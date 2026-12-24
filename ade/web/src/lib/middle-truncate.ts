/**
 * macOS-style middle truncation for a path: `~/iii/projects/tes…nes/iii-activity-monitor`.
 *
 * Cutting a path at its end loses the part that says which folder it is;
 * cutting its start loses where it lives. Finder keeps both ends and drops
 * the middle, and so does this: the final folder name always stays whole,
 * and the room left goes to the start of the path, keeping a few characters
 * of what precedes the folder name.
 */

export const ELLIPSIS = '…'

/** The final path segment with its leading `/` (`/iii-activity-monitor`), or the whole path. */
function splitTail(path: string): { head: string; tail: string } {
  const trimmed = path.length > 1 ? path.replace(/\/+$/, '') : path
  const cut = trimmed.lastIndexOf('/')
  if (cut <= 0) return { head: '', tail: trimmed }
  return { head: trimmed.slice(0, cut), tail: trimmed.slice(cut) }
}

/** `head` with `keep` of its characters left, split around one ellipsis. */
function squeeze(head: string, keep: number): string {
  if (keep >= head.length) return head
  // A hint of what precedes the folder name (up to three characters), and
  // everything else to the start: that is where the path's place lives.
  const back = Math.min(3, Math.floor(keep / 3))
  const front = keep - back
  return `${head.slice(0, front)}${ELLIPSIS}${back > 0 ? head.slice(head.length - back) : ''}`
}

/**
 * The longest middle-truncated form of `path` that `fits`. The final folder
 * name is never cut: when even `…/name` does not fit, that is what comes
 * back, and the caller's own end truncation shows as much of it as it can.
 */
export function middleTruncatePath(
  path: string,
  fits: (text: string) => boolean,
): string {
  if (fits(path)) return path
  const { head, tail } = splitTail(path)
  if (!head) return tail
  // Most characters of `head` that still fit beside the tail.
  let lo = 0
  let hi = head.length - 1
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2)
    if (fits(squeeze(head, mid) + tail)) lo = mid
    else hi = mid - 1
  }
  return squeeze(head, lo) + tail
}

/*
 * How long a name's end is comes from T3 Code (splitForMiddleTruncate in
 * apps/web/src/components/ui/middle-truncate.tsx at 72387102edd). Copyright (c)
 * 2026 T3 Tools Inc., MIT: see ade/NOTICE.
 */
const NAME_TAIL = 10
const MAX_SEGMENT_TAIL = 16
const MIN_WORD_TAIL = 4
const WORD_BREAK = /[-_./]/

/** A name as its characters, and where its end begins; `null` for a short one. */
function nameTail(name: string): { chars: string[]; cut: number } | null {
  const chars = Array.from(name)
  const segment = chars.length - chars.lastIndexOf('/') - 1
  const keep =
    segment > 0 && segment < chars.length && segment <= MAX_SEGMENT_TAIL
      ? segment
      : NAME_TAIL
  if (chars.length <= keep + 4) return null
  const cut = chars.length - keep
  const startsWord = (index: number) => WORD_BREAK.test(chars[index - 1])
  if (startsWord(cut)) return { chars, cut }
  // On a word ("machine", not "er-machine"): a shorter end first, so that the
  // start stays readable, then a longer one.
  for (let at = cut + 1; at <= chars.length - MIN_WORD_TAIL; at++)
    if (startsWord(at)) return { chars, cut: at }
  for (let at = cut - 1; at >= chars.length - MAX_SEGMENT_TAIL && at > 4; at--)
    if (startsWord(at)) return { chars, cut: at }
  return { chars, cut }
}

/**
 * The longest form of a name that `fits`, such as a branch's: its start says
 * what it is and its end tells it from its neighbours, so
 * `fix/sidebar-jum…split-view`. Unlike a path's last folder, a long last part
 * is cut too.
 */
export function middleTruncateName(
  name: string,
  fits: (text: string) => boolean,
): string {
  if (fits(name)) return name
  const split = nameTail(name)
  if (!split) return name
  const { chars, cut } = split
  const tail = chars.slice(cut).join('')
  const shown = (keep: number) =>
    `${chars.slice(0, keep).join('')}${ELLIPSIS}${tail}`
  let lo = 0
  let hi = cut - 1
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2)
    if (fits(shown(mid))) lo = mid
    else hi = mid - 1
  }
  return shown(lo)
}
