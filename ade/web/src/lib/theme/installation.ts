import { errorCode } from '@iii-dev/console-ui/format'
import { readAppearance, writeAppearance } from '../appearance-prefs'
import type { IiiClient } from '../iii-client'
import {
  type AddedTheme,
  addedThemes,
  areInstalled,
  asCopy,
  deleteHere,
  type NotKept,
  parseThemes,
  saveHere,
  takeOver,
  textOf,
  withTheme,
} from './library'

/**
 * The added themes on the server: the ADE worker keeps them for every browser
 * of this installation (`ade/src/functions/themes.rs`). Which one is chosen
 * stays each device's own.
 *
 * Until the worker has answered once, and with one that keeps no themes,
 * saving goes into this browser. What is there moves over, once, as soon as
 * the server is.
 */
type Server = Pick<IiiClient, 'call'>
let server: Server | null = null

/** Counts saves as they start and as they end: a list read meanwhile may be
 *  from before one, and would take it off the page again. */
let writes = 0

async function write(
  name: 'save' | 'delete',
  payload: Record<string, unknown>,
): Promise<NotKept | null> {
  writes += 1
  try {
    await server?.call(`ade::themes::${name}`, payload)
    return null
  } catch (error) {
    return errorCode(error) === 'THEMES_TOO_MANY' ? 'too many' : 'not reached'
  } finally {
    writes += 1
  }
}

/** Add a theme, or put it in the place of `instead`, which is its own id
 *  unless it was renamed. Says why where that failed, and changed nothing. */
export async function saveTheme(
  theme: AddedTheme,
  instead = theme.id,
): Promise<NotKept | null> {
  if (!server) {
    return areInstalled() ? 'not reached' : saveHere(theme, instead)
  }
  const failed = await write('save', { theme, instead })
  if (!failed) takeOver(withTheme(addedThemes(), theme, instead))
  return failed
}

export async function deleteTheme(id: string): Promise<NotKept | null> {
  if (!server) return areInstalled() ? 'not reached' : deleteHere(id)
  const failed = await write('delete', { id })
  if (!failed) takeOver(addedThemes().filter((theme) => theme.id !== id))
  return failed
}

const looks = ({ name, light, dark }: AddedTheme) =>
  textOf({ name, light, dark })

/** Bring this browser's themes to the server. One whose name is taken there by
 *  another theme goes by the next free name, and stays chosen. A move that
 *  stops half-way is taken up again: what is there already isn't sent twice. */
async function moveIn(to: Server, there: AddedTheme[]): Promise<AddedTheme[]> {
  const all = [...there]
  for (const theme of addedThemes()) {
    const same = all.find(({ id }) => id === theme.id)
    if (same && looks(same) === looks(theme)) continue
    const isTaken = (id: string) =>
      [...all, ...addedThemes()].some((one) => one.id === id)
    const moved = same ? asCopy(theme, isTaken) : theme
    await to.call('ade::themes::save', { theme: moved })
    all.push(moved)
    const { lightTheme, darkTheme } = readAppearance()
    if (moved.id !== theme.id) {
      writeAppearance({
        ...(lightTheme === theme.id && { lightTheme: moved.id }),
        ...(darkTheme === theme.id && { darkTheme: moved.id }),
      })
    }
  }
  return all
}

/** A theme an agent wants to show in the windows that have its chat open. */
export interface AgentChange {
  id: string
  session_id: string
  theme_id: string
}

/** Read the server's themes, and what an agent wants to show right now. Fails
 *  where the worker keeps none; the browser's stay as they are. */
export async function readInstallation(
  from: Server,
): Promise<AgentChange | null> {
  for (;;) {
    const before = writes
    const answer = await from.call<{
      themes?: unknown
      change?: AgentChange
    }>('ade::themes::read', {})
    const there = parseThemes(answer.themes)
    const all = areInstalled() ? there : await moveIn(from, there)
    if (writes !== before) continue
    server = from
    takeOver(all)
    return answer.change ?? null
  }
}

/** Test seam: as before the server was reached. */
export function forgetServerForTest(): void {
  server = null
}
