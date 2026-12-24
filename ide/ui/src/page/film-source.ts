/* Where a film says that its sound and pictures are. QuickTime and MP4 files are
   boxes, each with its size, its type and what is in it. A film can hold only
   the address of another one, and WebKit asks for that without a word; the
   tracks of one can have their data at another address too. */

/** The way down to the places that a track names. */
const INSIDE: Record<string, string> = { moov: '', trak: 'moov', mdia: 'trak', minf: 'mdia', dinf: 'minf' }
/** More boxes than any film of the size that is shown here has. */
const MOST_BOXES = 100_000

/** Why a film is not shown, or null for one that holds what it plays. A list of
    boxes that is broken or cut off ends there: the player says what it makes of
    such a file. */
export function dataElsewhere(film: DataView): string | null {
  let boxes = 0

  /** Calls `visit` with each box until one gives a reason. */
  const walk = (from: number, to: number, visit: (type: string, start: number, end: number) => string | null): string | null => {
    for (let at = from; at + 8 <= to; ) {
      if (++boxes > MOST_BOXES) return 'It has too many parts to look through.'
      const type = String.fromCharCode(film.getUint8(at + 4), film.getUint8(at + 5), film.getUint8(at + 6), film.getUint8(at + 7))
      let start = at + 8
      let size = film.getUint32(at)
      if (size === 0) size = to - at
      else if (size === 1) {
        if (at + 16 > to) return null
        size = film.getUint32(at + 8) * 2 ** 32 + film.getUint32(at + 12)
        start = at + 16
      }
      if (at + size < start) return null
      const found = visit(type, start, Math.min(to, at + size))
      if (found !== null) return found
      at += size
    }
    return null
  }

  const place = (_: string, start: number, end: number) =>
    // Its lowest bit says that the data is in this file. Without that and
    // without an address it names nothing.
    end - start > 4 && (film.getUint8(start + 3) & 1) === 0 ? 'Its sound or pictures are in another place, which is not loaded here.' : null

  const look = (parent: string) => (type: string, start: number, end: number): string | null => {
    if (parent === 'moov' && type === 'rmra') return 'It holds no film, only the address of another one, which is not loaded here.'
    if (parent === 'moov' && type === 'cmov') return 'Its header is packed in an old way of QuickTime, so it is not known what it would load.'
    if (parent === 'dinf' && type === 'dref') return walk(start + 8, end, place)
    return INSIDE[type] === parent ? walk(start, end, look(type)) : null
  }
  return walk(0, film.byteLength, look(''))
}
