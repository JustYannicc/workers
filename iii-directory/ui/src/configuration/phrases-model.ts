/** The setting `skill_phrases`: a list of phrases per skill id. A skill without
 *  one has those of its file; an empty list means none. */
export type SavedPhrases = Record<string, string[]>

/** What `directory::skills::list` says about a skill, as far as it matters here. */
export interface SkillRow {
  id: string
  title: string
  /** Absent on an older worker, and for a skill without any. */
  phrases?: string[]
  phrases_by?: 'person' | 'skill'
}

export interface PhraseRow {
  id: string
  title: string
  /** The person's list; null while the skill's own counts. */
  own: string[] | null
  inFile: string[]
}

/** Reads the setting, and leaves out what isn't in the right form. */
export function savedPhrases(value: unknown): SavedPhrases {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return {}
  return Object.fromEntries(
    Object.entries(value).flatMap(([id, phrases]) =>
      Array.isArray(phrases) ? [[id, phrases.filter((one): one is string => typeof one === 'string')]] : [],
    ),
  )
}

/** The skills to show: those with phrases, and those just added. */
export function phraseRows(skills: readonly SkillRow[], saved: SavedPhrases, added: readonly string[]): PhraseRow[] {
  const known = new Map(skills.map((skill) => [skill.id, skill]))
  const ids = new Set([
    ...Object.keys(saved),
    ...skills.filter((skill) => skill.phrases?.length).map((skill) => skill.id),
    ...added,
  ])
  return [...ids]
    .map((id) => {
      const skill = known.get(id)
      return {
        id,
        title: skill?.title || id,
        own: saved[id] ?? null,
        inFile: skill?.phrases_by === 'skill' ? (skill.phrases ?? []) : [],
      }
    })
    .sort((a, b) => a.title.localeCompare(b.title))
}

/** The phrases in a field: parted by commas, each once. */
export function phrasesIn(text: string): string[] {
  const phrases = text.split(/[,\n]/).map((phrase) => phrase.replace(/\s+/g, ' ').trim())
  return [...new Set(phrases.filter(Boolean))]
}

/** The setting with other phrases for one skill; `null` takes its entry out.
 *  Undefined once nothing is left. */
export function withPhrases(saved: SavedPhrases, id: string, phrases: string[] | null): SavedPhrases | undefined {
  const { [id]: _before, ...rest } = saved
  const next = phrases ? { ...rest, [id]: phrases } : rest
  return Object.keys(next).length > 0 ? next : undefined
}
