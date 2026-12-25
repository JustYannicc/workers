import {
  type AppearancePrefs,
  readAppearance,
  writeAppearance,
} from '../appearance-prefs'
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

/** The person's choice, for one mode or for both. An agent's look ends here. */
export function choose(ids: Partial<Record<Mode, string>>): void {
  writeAppearance({
    ...(ids.light && { lightTheme: ids.light }),
    ...(ids.dark && { darkTheme: ids.dark }),
    agentLook: null,
  })
}

/** Make a theme an agent offers the person's, so that no agent changes it any
 *  more. It still says who made it. */
export async function keepTheme(theme: AddedTheme): Promise<NotKept | null> {
  if (!theme.offered) return null
  const { offered: _, ...kept } = theme
  return saveTheme(kept)
}

/** Back to what the person had. */
export const undoAgentLook = (): void => {
  writeAppearance({ agentLook: null })
}

/** Choose what an agent shows. Says why where that failed. */
export async function keepAgentLook(): Promise<NotKept | null> {
  const look = readAppearance().agentLook
  if (!look) return null
  const theme = look.theme ?? findTheme(look.id)
  const failed = look.theme ? await keepTheme(look.theme) : null
  if (failed) return failed
  const has = (mode: Mode) => look.id === OWN_LOOK || theme?.[mode]
  choose({
    ...(has('light') && { light: look.id }),
    ...(has('dark') && { dark: look.id }),
  })
  return null
}
