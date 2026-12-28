/**
 * The proven id of each engine in the list (`provenEngineId`), as of its last
 * check. Kept beside the list and not in it: it says nothing the person
 * entered, and no address, token or namespace is ever read through it.
 */

import {
  ENGINE_IDS_KEY,
  type EngineChoice,
  engineChoices,
  HOME_ENGINE_ID,
  rawLocalStorage,
  type SavedEngine,
} from './engines'

interface Known {
  id: string
  /** Where it was: an engine with another address since is asked again. */
  url: string
}

function load(): Record<string, Known> {
  try {
    const kept: unknown = JSON.parse(
      rawLocalStorage()?.getItem(ENGINE_IDS_KEY) ?? '{}',
    )
    if (typeof kept !== 'object' || kept === null) return {}
    return Object.fromEntries(
      Object.entries(kept).filter(
        ([, known]) =>
          typeof known?.id === 'string' && typeof known?.url === 'string',
      ),
    )
  } catch {
    return {}
  }
}

const urlOf = (saved: SavedEngine | undefined) => saved?.url ?? HOME_ENGINE_ID

/** What a check of this engine found; without an id nothing is known. */
export function noteEngineId(
  saved: SavedEngine | undefined,
  id: string | undefined,
): void {
  const known = load()
  const entry = saved?.id ?? HOME_ENGINE_ID
  if (known[entry]?.id === id && known[entry]?.url === urlOf(saved)) return
  if (id) known[entry] = { id, url: urlOf(saved) }
  else if (known[entry]) delete known[entry]
  else return
  const listed = new Set(engineChoices().map((choice) => choice.id))
  try {
    rawLocalStorage()?.setItem(
      ENGINE_IDS_KEY,
      JSON.stringify(
        Object.fromEntries(
          Object.entries(known).filter(([entry]) => listed.has(entry)),
        ),
      ),
    )
  } catch {
    // Full or refused: it is asked again next time.
  }
}

/** The engine in the list that has proven this id. */
export function engineWithId(id: string | undefined): EngineChoice | undefined {
  if (!id) return undefined
  const known = load()
  return engineChoices().find(
    (choice) =>
      known[choice.id]?.id === id &&
      known[choice.id]?.url === urlOf(choice.saved),
  )
}
