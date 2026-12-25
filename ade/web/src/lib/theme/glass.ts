import {
  type Color,
  flatten,
  formatColor,
  mix,
  parseColor,
  readableOn,
} from './color'
import { BLACK, type Mode, type Role, WHITE } from './palette'

/**
 * See-through menus. What lies behind one can be anything, a picture or a
 * worker's page, so its text is measured over the two worst cases, black and
 * white, at the chosen strength, and moved where it wouldn't read there. Blur
 * alone promises nothing: a white picture stays white. In dark mode it is
 * dimmed as well, or quiet text would have to be as bright as the rest.
 *
 * The page's own colours stay as they are; `.glass` in `index.css` puts these
 * in their place inside a menu.
 */

/** How much shines through at most, in percent. Beyond it, quiet and strong
 *  text would have to look the same to be read. */
export const MAX_GLASS = 30

/** White as a dark menu's `brightness(0.6)` leaves it (`index.css`). */
export const DIMMED = 0.6
const DIMMED_WHITE = parseColor(
  `rgb(${255 * DIMMED} ${255 * DIMMED} ${255 * DIMMED})`,
) as Color

/** What is written in a menu, in the order it falls back when the stylesheet
 *  works a colour out by itself. */
export const GLASS_INKS = [
  'foreground',
  'popover-foreground',
  'accent-foreground',
  'muted-foreground',
  'ink-ghost',
  'accent-ink',
  'destructive',
  'warning',
  'success',
  'skill',
] as const satisfies readonly Role[]
export type GlassInk = (typeof GLASS_INKS)[number]

/** Surfaces a menu's text can stand on: the menu over black and over white,
 *  alone and under a status tint, and its solid rows. */
export function glassGrounds(
  mode: Mode,
  read: (role: Role) => Color | null,
  through: number,
): Color[] {
  const popover = read('popover') ?? WHITE
  const seeThrough = { ...popover, alpha: 1 - through / 100 }
  const brightest = mode === 'dark' ? DIMMED_WHITE : WHITE
  const ends = [flatten(seeThrough, BLACK), flatten(seeThrough, brightest)]
  const tints = (['destructive', 'warning', 'success'] as const).flatMap(
    (role) => {
      const tint = read(role)
      return tint
        ? ends.map((end) => flatten({ ...tint, alpha: 0.12 }, end))
        : []
    },
  )
  const row = read('accent') ?? popover
  const selected = mix(row, read('foreground') ?? BLACK, 0.08)
  return [...ends, ...tints, flatten(row, popover), flatten(selected, popover)]
}

/** The text colours of a menu that `through` percent shine through. */
export function glassInks(
  mode: Mode,
  read: (role: Role) => Color | null,
  through: number,
): Partial<Record<GlassInk, string>> {
  const grounds = glassGrounds(mode, read, through)
  const inks: Partial<Record<GlassInk, string>> = {}
  for (const role of GLASS_INKS) {
    const own = read(role)
    if (!own) continue
    const solid = flatten(own, read('popover') ?? WHITE)
    inks[role] = formatColor(readableOn(solid, grounds, 4.55, mode))
  }
  return inks
}

/**
 * Put the menus' colours on the page, for the theme that is painted now, or
 * take them off (`through` 0). The rest is the stylesheet's.
 */
export function paintGlass(mode: Mode, through: number): void {
  const root = document.documentElement
  const styles = through > 0 ? getComputedStyle(root) : null
  const own: Partial<Record<Role, string>> = {
    // The stylesheet's own, which no variable of the palette holds.
    'ink-ghost': '--muted-foreground',
    'accent-ink': '--color-accent-ink',
  }
  const read = (role: Role) =>
    parseColor(styles?.getPropertyValue(`--${role}`).trim()) ??
    parseColor(styles?.getPropertyValue(own[role] ?? '').trim())
  const inks = styles ? glassInks(mode, read, through) : {}
  for (const role of GLASS_INKS) {
    const ink = inks[role]
    if (ink) root.style.setProperty(`--glass-${role}`, ink)
    else root.style.removeProperty(`--glass-${role}`)
  }
  if (through > 0) {
    root.style.setProperty('--glass', `${through}%`)
    root.setAttribute('data-glass', '')
  } else {
    root.style.removeProperty('--glass')
    root.removeAttribute('data-glass')
  }
}
