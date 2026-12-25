import {
  type AgentLook,
  type AppearancePrefs,
  readAppearance,
  writeAppearance,
} from '../appearance-prefs'
import { bootEngineId } from '../engine-storage'
import { saveTheme } from './installation'
import { type AddedTheme, findTheme, type NotKept } from './library'
import type { Mode } from './palette'
import { OWN_LOOK } from './themes'

const FIELD = { light: 'lightTheme', dark: 'darkTheme' } as const

/** What is painted for `mode`: an agent's look where it has colours for it,
 *  else what the person chose. No theme is iii's own look. */
export function onScreen(
  mode: Mode,
  prefs: AppearancePrefs,
): { id: string; theme?: AddedTheme; byAgent: boolean } {
  const look = prefs.agentLook
  if (look) {
    const theme = look.theme ?? findTheme(look.id)
    if (look.id === OWN_LOOK || theme?.[mode]) {
      return { id: look.id, theme, byAgent: true }
    }
  }
  const id = prefs[FIELD[mode]]
  return { id, theme: findTheme(id), byAgent: false }
}

/** Counts what the person does for each mode. A choice may wait for the
 *  server, and by then the last thing they did counts. */
const latest: Record<Mode, number> = { light: 0, dark: 0 }
const MODES = ['light', 'dark'] as const

/** The person's choice, for one mode or for both. An agent's look ends here. */
export function choose(ids: Partial<Record<Mode, string>>): void {
  for (const mode of MODES) if (ids[mode]) latest[mode] += 1
  writeAppearance({
    ...(ids.light && { lightTheme: ids.light }),
    ...(ids.dark && { darkTheme: ids.dark }),
    agentLook: null,
  })
}

/**
 * Choose `ids` once `theme` is the person's: one an agent offers is saved as
 * theirs first, so that no agent changes it any more. It still says who made
 * it. Says why where that failed, and has chosen nothing then.
 */
export async function chooseOffered(
  theme: AddedTheme,
  ids: Partial<Record<Mode, string>>,
): Promise<NotKept | null> {
  for (const mode of MODES) if (ids[mode]) latest[mode] += 1
  const mine = { ...latest }
  // Kept in another browser meanwhile, and maybe changed there: that one stays.
  const now = findTheme(theme.id)
  if (!now || now.offered) {
    const { offered: _, ...kept } = theme
    const failed = await saveTheme(kept)
    if (failed) return failed
  }
  const still = (mode: Mode) =>
    latest[mode] === mine[mode] ? ids[mode] : undefined
  const [light, dark] = [still('light'), still('dark')]
  if (light || dark) choose({ light, dark })
  return null
}

/** Back to what the person had. */
export const undoAgentLook = (): void => {
  for (const mode of MODES) latest[mode] += 1
  writeAppearance({ agentLook: null })
}

/** An offered theme can only be kept where it is: on its own engine. */
export const canKeep = (look: AgentLook): boolean =>
  !look.theme?.offered || look.engine === bootEngineId()

/** Choose what an agent shows. Says why where that failed. */
export async function keepAgentLook(): Promise<NotKept | null> {
  const look = readAppearance().agentLook
  if (!look || !canKeep(look)) return null
  const theme = look.theme ?? findTheme(look.id)
  const has = (mode: Mode) => look.id === OWN_LOOK || theme?.[mode]
  const ids = {
    ...(has('light') && { light: look.id }),
    ...(has('dark') && { dark: look.id }),
  }
  if (look.theme?.offered) return chooseOffered(look.theme, ids)
  choose(ids)
  return null
}
