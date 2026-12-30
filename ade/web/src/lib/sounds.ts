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
 * Where a browser kept two of them before the engine did. The clicks go to
 * the engine with the first browser that has a choice. The bell stays that
 * browser's own until somebody chooses: which device rings is also a choice
 * of the device, and one silent browser must not silence all of them.
 */
const OLD_KEYS: Record<string, { key: string; moves: boolean }> = {
  'console-sounds-clicks': { key: 'iii-ui-sounds-enabled', moves: true },
  'console-sounds-done': { key: 'iii-completion-bell-enabled', moves: false },
}

/** What is stored in this browser. */
interface Copy {
  choices: Record<string, SoundChoice>
  /** Entries this browser has read from the engine: from then on it leads. */
  read: string[]
}

interface Sounds {
  /** What counts in this browser, its old choices included. */
  choices: Record<string, SoundChoice>
  copy: Copy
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
  const old = Object.values(OLD_KEYS).map(({ key }) => stored(key))
  const raw = JSON.stringify([saved, old])
  if (last?.raw === raw) return last.sounds
  let parsed: Partial<Copy> = {}
  try {
    parsed = (JSON.parse(saved ?? '{}') ?? {}) as Partial<Copy>
  } catch {
    /* a damaged copy counts as none */
  }
  const copy: Copy = {
    choices: {},
    read: Array.isArray(parsed.read) ? parsed.read : [],
  }
  const choices: Sounds['choices'] = {}
  for (const { id } of SOUND_SETTINGS) {
    copy.choices[id] = parseSoundChoice(parsed.choices?.[id])
    choices[id] = copy.choices[id] ?? oldChoice(id, copy.read)
  }
  last = { raw, sounds: { choices, copy } }
  return last.sounds
}

function oldChoice(id: string, read: readonly string[]): SoundChoice {
  const old = OLD_KEYS[id]
  if (!old || (old.moves && read.includes(id))) return null
  const value = stored(old.key)
  return value === null ? null : value === 'false' ? 'off' : 'on'
}

function choose(id: string, choice: SoundChoice, read = false): void {
  const { copy } = getSounds()
  const raw = JSON.stringify({
    choices: { ...copy.choices, [id]: choice },
    read: read && !copy.read.includes(id) ? [...copy.read, id] : copy.read,
  } satisfies Copy)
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
  const { choices, copy } = getSounds()
  const wanted = (setting: SoundSetting | undefined) => {
    if (!setting) return false
    const { id } = setting
    // Not known yet is not "never chosen": it may be off.
    const known =
      choices[id] !== null || copy.read.includes(id) || answered.has(id)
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
        const { choices, copy } = getSounds()
        // Chosen here before the engine had the entry: it goes up once.
        const mine = OLD_KEYS[id]?.moves ? choices[id] : copy.choices[id]
        if (theirs.choice === null && mine !== null && !copy.read.includes(id)) {
          await engine.write(id, mine)
          choose(id, mine, true)
        } else if (
          theirs.choice !== copy.choices[id] ||
          !copy.read.includes(id)
        ) {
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
  const before = getSounds().copy.choices[id]
  const mine = (writes.get(id) ?? 0) + 1
  writes.set(id, mine)
  choose(id, on ? 'on' : 'off')
  // An ADE worker without the entries: the choice stays in this browser and
  // goes to the engine once it has them.
  if (!getSounds().copy.read.includes(id)) return
  try {
    await engine.write(id, on ? 'on' : 'off')
  } catch (error) {
    if (writes.get(id) === mine) choose(id, before)
    throw error
  }
}
