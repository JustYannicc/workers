import {
  type AgentLook,
  type AppearancePrefs,
  readAppearance,
  writeAppearance,
} from '../appearance-prefs'
import { bootEngineId } from '../engine-storage'
import { saveTheme } from './installation'
import { type AddedTheme, findTheme, type NotKept, textOf } from './library'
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

/** The person's choice, for one mode or for both. An agent's look ends here. */
export function choose(ids: Partial<Record<Mode, string>>): void {
  writeAppearance({
    ...(ids.light && { lightTheme: ids.light }),
    ...(ids.dark && { darkTheme: ids.dark }),
    agentLook: null,
  })
}

/** What the person sees and has chosen. While the server is asked they may do
 *  something else, and the later one counts. */
const state = (): string => {
  const { lightTheme, darkTheme, agentLook, agentChange } = readAppearance()
  return textOf({ lightTheme, darkTheme, agentLook, agentChange })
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
  const before = state()
  // Kept in another browser meanwhile, and maybe changed there: that one stays.
  const now = findTheme(theme.id)
  if (!now || now.offered) {
    const { offered: _, ...kept } = theme
    const failed = await saveTheme(kept)
    if (failed) return failed
  }
  if (state() === before) choose(ids)
  return null
}

/** Back to what the person had. */
export const undoAgentLook = (): void => {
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
