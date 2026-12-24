import type { Attachment } from '@/types/chat'

/** What stands in the composer. */
export interface ComposerContent {
  text: string
  attachments: readonly Attachment[]
}

type Content = { text: string; attachments: readonly Attachment[] }

/**
 * What `there` lacks of `message`, its words and each of its files, and what
 * `there` holds besides: two equal messages need their words twice.
 */
export function lacks(
  message: Content,
  there: Content,
): { missing: { text: string; attachments: Attachment[] }; rest: Content } {
  const at = placeOf(message.text, there.text)
  const left = [...there.attachments]
  const missing = message.attachments.filter((file) => {
    const chip = left.findIndex((other) => other.id === file.id)
    const same =
      chip === -1 ? left.findIndex((other) => sameFile(file, other)) : chip
    if (same !== -1) left.splice(same, 1)
    return same === -1
  })
  const words = message.text.trim()
  return {
    missing: {
      text: at === -1 ? message.text : '',
      // A place in words that stand elsewhere now says nothing.
      attachments:
        at === -1 ? missing : missing.map((a) => ({ ...a, offset: 0 })),
    },
    rest: {
      text:
        at === -1
          ? there.text
          : `${there.text.slice(0, at)}\n${there.text.slice(at + words.length)}`,
      attachments: left,
    },
  }
}

/** The words, with anything written around them, but not inside a longer word:
 *  "the plums" stands in "And the plums!", not in "the plumsy ones". */
export function standsIn(words: string, text: string): boolean {
  return placeOf(words, text) !== -1
}

/** Where they stand; -1 = nowhere. No words stand anywhere. */
function placeOf(words: string, text: string): number {
  const wanted = words.trim()
  if (wanted === '') return 0
  let at = text.indexOf(wanted)
  if (at === -1) return -1
  // Asked of the platform, not of the spaces: Chinese has none.
  const parts = WORDS.segment(text)
  const isEdge = (i: number) =>
    i === text.length || parts.containing(i)?.index === i
  while (at !== -1 && !(isEdge(at) && isEdge(at + wanted.length))) {
    at = text.indexOf(wanted, at + 1)
  }
  return at
}

const WORDS = new Intl.Segmenter(undefined, { granularity: 'word' })

/** The same file, attached again by hand. */
function sameFile(a: Attachment, b: Attachment): boolean {
  return a.name === b.name && a.size === b.size && a.type === b.type
}
