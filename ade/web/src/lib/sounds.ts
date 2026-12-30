/**
 * Every sound iii makes by itself, and whether the person wants it.
 *
 * `sounds.json` is the list: one line per kind, read here and by the ADE
 * worker, which makes one `configuration` entry of each. The choice is kept
 * on the engine, so every device follows; this browser keeps a copy for the
 * first paint, for offline, and for an ADE worker that has no entries yet.
 * Until it knows what was chosen, iii stays silent.
 *
 * A new sound gets a line in the list and asks `soundOn` first.
 * `sounds.conformance.test.ts` fails for one that doesn't.
 */
import list from './sounds.json'

export type SoundKind = 'clicks' | 'done'
/** `null` is "never chosen": a better default later still reaches it. */
export type SoundChoice = 'on' | 'off' | null

export interface SoundSetting {
  id: string
  name: string
  description: string
  values: readonly string[]
  /** What counts while nobody has chosen. */
  default: string
  /** An agent may change it when the person asks. */
  agent: boolean
  /** Missing on the main switch. */
  kind?: SoundKind
}

export const SOUND_SETTINGS = list as readonly SoundSetting[]
export const ALL_SOUNDS = SOUND_SETTINGS[0]
export const SOUND_KINDS = SOUND_SETTINGS.slice(1)

const COPY_KEY = 'iii-sounds'
/**
 * Where a browser kept the clicks before the engine did: the first browser
 * with a choice takes it along. The bell's old switch stays what it was,
 * this device's own (`completion-bell.ts`): one silent device must not
 * silence all of them.
 */
const OLD_KEYS: Record<string, string> = {
  'console-sounds-clicks': 'iii-ui-sounds-enabled',
}

/** What this browser knows, as it is stored. */
interface Sounds {
  choices: Record<string, SoundChoice>
  /** Entries it has read from the engine: from then on the engine leads. */
  read: string[]
}

export function isSoundConfiguration(entry: {
  id: string
  metadata?: unknown
}): boolean {
  return (
    SOUND_SETTINGS.some((setting) => setting.id === entry.id) &&
    entry.metadata !== null &&
    typeof entry.metadata === 'object' &&
    'iii_console' in entry.metadata &&
    entry.metadata.iii_console === 'sounds'
  )
}

export function parseSoundChoice(value: unknown): SoundChoice {
  return value === 'on' || value === 'off' ? value : null
}

const listeners = new Set<() => void>()
/** Used where the browser blocks storage; a choice then lasts until a reload. */
let unstored: string | null = null
let last: { raw: string; sounds: Sounds } | null = null
/** Entries the engine has answered for since the page opened. */
const answered = new Set<string>()

function stored(key: string): string | null {
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}

/** The same object until one of the choices changes. */
export function getSounds(): Sounds {
  const saved = stored(COPY_KEY) ?? unstored
  const raw = JSON.stringify([saved, Object.values(OLD_KEYS).map(stored)])
  if (last?.raw === raw) return last.sounds
  let parsed: Partial<Sounds> = {}
  try {
    parsed = (JSON.parse(saved ?? '{}') ?? {}) as Partial<Sounds>
  } catch {
    /* a damaged copy counts as none */
  }
  const read = Array.isArray(parsed.read) ? parsed.read : []
  const choices: Sounds['choices'] = {}
  for (const { id } of SOUND_SETTINGS) {
    choices[id] =
      parseSoundChoice(parsed.choices?.[id]) ??
      (read.includes(id) ? null : oldChoice(id))
  }
  last = { raw, sounds: { choices, read } }
  return last.sounds
}

function oldChoice(id: string): SoundChoice {
  const value = OLD_KEYS[id] ? stored(OLD_KEYS[id]) : null
  return value === null ? null : value === 'false' ? 'off' : 'on'
}

function choose(id: string, choice: SoundChoice, read = false): void {
  const sounds = getSounds()
  const raw = JSON.stringify({
    choices: { ...sounds.choices, [id]: choice },
    read:
      read && !sounds.read.includes(id) ? [...sounds.read, id] : sounds.read,
  } satisfies Sounds)
  try {
    localStorage.setItem(COPY_KEY, raw)
    unstored = null
  } catch {
    unstored = raw
  }
  for (const listener of listeners) listener()
}

export function subscribeSounds(listener: () => void): () => void {
  const onStorage = (event: StorageEvent) => {
    // On a second engine the key has that engine's prefix.
    if (event.key === null || event.key.endsWith(COPY_KEY)) listener()
  }
  listeners.add(listener)
  window.addEventListener('storage', onStorage)
  return () => {
    listeners.delete(listener)
    window.removeEventListener('storage', onStorage)
  }
}

export function isOn(setting: SoundSetting, choice: SoundChoice): boolean {
  return (choice ?? setting.default) !== 'off'
}

/** Ask this before any sound: the main switch and the kind's own. */
export function soundOn(kind: SoundKind): boolean {
  const { choices, read } = getSounds()
  const wanted = (setting: SoundSetting | undefined) => {
    if (!setting) return false
    const { id } = setting
    // Not known yet is not "never chosen": it may be off.
    const known = choices[id] !== null || read.includes(id) || answered.has(id)
    return known && isOn(setting, choices[id])
  }
  return (
    wanted(ALL_SOUNDS) &&
    wanted(SOUND_KINDS.find((setting) => setting.kind === kind))
  )
}

/** The engine's side, handed in so that playing a sound loads no client. */
export interface SoundEntries {
  /** `null` where the engine has no such entry of ours. */
  read: (id: string) => Promise<{ choice: SoundChoice } | null>
  write: (id: string, choice: SoundChoice) => Promise<unknown>
}

const writes = new Map<string, number>()

/** Bring this browser in line with the engine, whose value counts. */
export async function readSounds(engine: SoundEntries): Promise<void> {
  await Promise.all(
    SOUND_SETTINGS.map(async ({ id }) => {
      const before = writes.get(id) ?? 0
      try {
        const theirs = await engine.read(id)
        answered.add(id)
        // Changed here while the answer was on its way: that one is newer.
        if (theirs === null || (writes.get(id) ?? 0) !== before) return
        const { choices, read } = getSounds()
        const mine = choices[id]
        // Chosen here before the engine had the entry: it goes up once.
        if (theirs.choice === null && mine !== null && !read.includes(id)) {
          await engine.write(id, mine)
          choose(id, mine, true)
        } else if (theirs.choice !== mine || !read.includes(id)) {
          choose(id, theirs.choice, true)
        }
      } catch {
        /* no answer: the copy counts until there is one */
      }
    }),
  )
}

/** Change one switch: heard at once, and taken back if it can't be saved. */
export async function setSound(
  engine: SoundEntries,
  id: string,
  on: boolean,
): Promise<void> {
  const before = getSounds().choices[id]
  const mine = (writes.get(id) ?? 0) + 1
  writes.set(id, mine)
  choose(id, on ? 'on' : 'off')
  // An ADE worker without the entries: the choice stays in this browser and
  // goes to the engine once it has them.
  if (!getSounds().read.includes(id)) return
  try {
    await engine.write(id, on ? 'on' : 'off')
  } catch (error) {
    if (writes.get(id) === mine) choose(id, before)
    throw error
  }
}
