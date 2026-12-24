/**
 * Search over the models of every harness. Each word typed has to match
 * somewhere: in the model's name, its id, its provider's or its harness's
 * name. The better the place and the closer the match, the higher the model;
 * a word that no model has as typed may be one slip of the finger away.
 */

export interface SearchFields {
  /** From the most telling to the least: the name first. */
  texts: readonly string[]
  favorite?: boolean
}

const PLACE = 10
const LOOSE = 100
const FAVORITE = 5

const fold = (text: string) =>
  text.normalize('NFKD').replace(/\p{M}/gu, '').toLowerCase()

/** Names and queries alike: `gpt-6.3 astra` is `gpt`, `6.3`, `astra`. */
const wordsOf = (text: string) => text.split(/[^\p{L}\p{N}.]+/u).filter(Boolean)

const squeeze = (text: string) => text.replace(/[^\p{L}\p{N}]+/gu, '')

/** Whether one letter too many, too few, wrong or swapped makes `a` into `b`. */
export function oneSlipApart(a: string, b: string): boolean {
  if (Math.abs(a.length - b.length) > 1) return false
  let at = 0
  while (at < a.length && at < b.length && a[at] === b[at]) at += 1
  const restA = a.slice(at)
  const restB = b.slice(at)
  return (
    restA.slice(1) === restB.slice(1) ||
    restA.slice(1) === restB ||
    restA === restB.slice(1) ||
    (restA.length > 1 &&
      restA[0] === restB[1] &&
      restA[1] === restB[0] &&
      restA.slice(2) === restB.slice(2))
  )
}

function scoreAsTyped(word: string, texts: readonly string[]): number | null {
  for (const [place, text] of texts.entries()) {
    const at = text.indexOf(word)
    if (at < 0) {
      // `gpt6` for GPT-6, `opus56` for Opus 5.6.
      if (word.length > 2 && squeeze(text).includes(squeeze(word)))
        return place * PLACE + 6
      continue
    }
    const starts = at === 0 || !/[\p{L}\p{N}]/u.test(text[at - 1])
    return place * PLACE + (starts ? 0 : 4)
  }
  return null
}

function scoreTypo(word: string, texts: readonly string[]): number | null {
  // Short words and numbers are too easily one slip from something else.
  if (word.length < 4 || /\d/.test(word)) return null
  for (const [place, text] of texts.entries()) {
    // Compared with the start of a longer word too: `asrt` while typing.
    const near = wordsOf(text).some(
      (known) =>
        oneSlipApart(word, known) ||
        (known.length > word.length &&
          oneSlipApart(word, known.slice(0, word.length))),
    )
    if (near) return LOOSE + place * PLACE
  }
  return null
}

/** The items that match `query`, best first; all of them for an empty one. */
export function searchModels<T>(
  items: readonly T[],
  query: string,
  fieldsOf: (item: T) => SearchFields,
): T[] {
  const words = wordsOf(fold(query))
  if (words.length === 0) return [...items]
  const phrase = fold(query).trim()
  const entries = items.map((item, order) => {
    const { texts, favorite } = fieldsOf(item)
    return { item, order, folded: texts.map(fold), favorite }
  })
  // `codex` is one letter from `code`: guess only at a word nobody has.
  const scorers = words.map((word) =>
    entries.some(({ folded }) => scoreAsTyped(word, folded) !== null)
      ? scoreAsTyped
      : scoreTypo,
  )
  return entries
    .flatMap(({ item, order, folded, favorite }) => {
      let score = favorite ? -FAVORITE : 0
      if (folded[0] === phrase) score -= LOOSE
      for (const [index, word] of words.entries()) {
        const found = scorers[index](word, folded)
        if (found === null) return []
        score += found
      }
      return [{ item, score, order }]
    })
    .sort((a, b) => a.score - b.score || a.order - b.order)
    .map(({ item }) => item)
}
