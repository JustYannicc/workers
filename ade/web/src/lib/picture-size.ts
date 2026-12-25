/** Sizes of pictures drawn before, by address, so that a row drawn again
 *  keeps exactly their room. Of this page only: a reload finds the browser's
 *  cache warm and learns them again. */
export interface PictureSize {
  width: number
  height: number
}

const MOST_KNOWN = 500
const known = new Map<string, PictureSize>()

export function knownPictureSize(src: string): PictureSize | undefined {
  return known.get(src)
}

/** The size of a loaded picture; undefined for one that has none (some SVGs). */
export function learnPictureSize(
  src: string,
  { naturalWidth: width, naturalHeight: height }: HTMLImageElement,
): PictureSize | undefined {
  if (!width || !height) return undefined
  known.delete(src)
  known.set(src, { width, height })
  if (known.size > MOST_KNOWN) {
    known.delete(known.keys().next().value as string)
  }
  return { width, height }
}

/** A line of text from here down is held by the list (`keepReadingLine`). */
const HELD_FROM_PX = 24

/**
 * Whether taking its real size now would move text somebody reads: the list
 * stands still (nobody follows its end), and what comes after the picture is
 * on screen. A picture above or below the view may change; the list keeps
 * the reader's place then.
 */
export function wouldMoveText(picture: HTMLElement): boolean {
  const list = picture.closest<HTMLElement>('[data-message-list]')
  if (list?.dataset.tailScroll !== 'paused') return false
  const view = list.getBoundingClientRect()
  const { bottom } = picture.getBoundingClientRect()
  return bottom > view.top + HELD_FROM_PX && bottom < view.bottom
}
