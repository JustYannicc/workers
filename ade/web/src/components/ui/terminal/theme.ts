import type { GhosttyColor, GhosttyTheme } from './src/core'

/* The 16 ANSI colours, in order: black, red, green, yellow, blue, magenta,
   cyan, white, then the bright ones. The same two sets the IDE's terminal
   uses (ide/ui/src/page/terminal-palette.ts). */
const DARK_ANSI = [
  0x484f58, 0xff7b72, 0x3fb950, 0xd29922, 0x58a6ff, 0xbc8cff, 0x39c5cf,
  0xb1bac4, 0x6e7681, 0xffa198, 0x56d364, 0xe3b341, 0x79c0ff, 0xd2a8ff,
  0x56d4dd, 0xf0f6fc,
].map(unpack)
const LIGHT_ANSI = [
  0x24292f, 0xcf222e, 0x116329, 0x7d4e00, 0x0550ae, 0x8250df, 0x1b7c83,
  0x6e7781, 0x57606a, 0xa40e26, 0x0f5323, 0x633c01, 0x0a3069, 0x6639ba,
  0x106b70, 0x24292f,
].map(unpack)

function unpack(hex: number): GhosttyColor {
  return { r: hex >> 16, g: (hex >> 8) & 0xff, b: hex & 0xff }
}

/** Reads a computed `rgb(…)` or `color(srgb …)`; null for anything else. */
export function parseComputedColor(value: string): GhosttyColor | null {
  const match = /^(rgba?|color)\((?:srgb )?([^)]*)\)$/.exec(value.trim())
  if (!match) return null
  const scale = match[1] === 'color' ? 255 : 1
  const [r, g, b] = match[2]
    .split(/[\s,/]+/)
    .map((part) =>
      Math.max(
        0,
        Math.min(255, Math.round((Number.parseFloat(part) || 0) * scale)),
      ),
    )
  return b === undefined ? null : { r, g, b }
}

/** Any CSS colour as sRGB: mixing it with itself makes the browser convert
    it, so an `oklch()` token works too. */
function toRgb(element: HTMLElement, color: string): GhosttyColor | null {
  const probe = element.ownerDocument.createElement('span')
  probe.style.color = `color-mix(in srgb, ${color}, ${color})`
  element.append(probe)
  const mixed = getComputedStyle(probe).color
  probe.remove()
  return parseComputedColor(mixed)
}

/** The terminal's colours: the element's own background and text colour, and
    the ANSI set that is legible on that background. */
export function readTerminalTheme(element: HTMLElement): GhosttyTheme {
  const styles = getComputedStyle(element)
  const background = toRgb(element, styles.backgroundColor) ?? unpack(0x1a1b1e)
  const foreground = toRgb(element, styles.color) ?? unpack(0xe6e6e6)
  const { r, g, b } = background
  const light = (r * 299 + g * 587 + b * 114) / 1000 > 140
  return {
    background,
    foreground,
    cursor: foreground,
    palette: light ? LIGHT_ANSI : DARK_ANSI,
  }
}
