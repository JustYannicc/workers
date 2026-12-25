/**
 * Colours a page draws by itself, read from its CSS and scripts without a
 * parser. A theme changes the console's tokens; a colour written out stays
 * what it is, and can end up as white on white. `lint-worker-ui.mjs` reports
 * the findings. Hex, `rgb()` and `hsl()` in CSS are its `hex-color` rule's.
 */

const NAMED =
  'black|white|red|green|blue|yellow|orange|purple|pink|brown|gr[ae]y|cyan|magenta|teal|navy|maroon|olive|lime|aqua|fuchsia|silver|gold|indigo|violet|crimson|coral|salmon|tomato|orchid|turquoise|(?:dark|light|medium|deep|hot|pale|dim|slate|steel|royal|sky|sea|forest|spring|lawn|mid|dodger|cadet|corn|fire|indian|rosy|saddle|sandy)[a-z]+'
/** What a colour can be given to, in CSS, in a style object or in an SVG. */
const TAKES_COLOR = '(?:[\\w-]*color|background(?:-image)?|border(?:-(?:top|right|bottom|left|block|inline)(?:-(?:start|end))?)?|outline|fill|stroke|box-shadow|text-shadow|boxShadow|textShadow|text-decoration|column-rule)'

const NAMED_WORD = new RegExp(`(?<![\\w-])(?:${NAMED})(?![\\w-])`, 'i')
const OTHER_FORMS = /\b(?:oklch|oklab|lch|lab|hwb|color)\(\s*[\d.a-z]/i
const CSS_PROPERTY = new RegExp(`^${TAKES_COLOR}$`)

/**
 * A value without its quoted text, and without what stands in `var()`,
 * `url()` and `color-mix()`: `var(--x, white)` has a value for when the token
 * is missing, and a mix starts from a token.
 */
function bare(value) {
  const text = value.replace(/"[^"]*"|'[^']*'/g, ' ')
  let out = ''
  for (let i = 0; i < text.length; i++) {
    if (text[i] !== '(' || !/\b(?:var|url|color-mix)$/i.test(out.slice(-10))) {
      out += text[i]
      continue
    }
    for (let depth = 0; i < text.length; i++) {
      if (text[i] === '(') depth++
      else if (text[i] === ')' && --depth === 0) break
    }
    out += ' '
  }
  return out
}

/** Whether a declaration writes a colour out. */
export function drawsColor(property, value) {
  if (!CSS_PROPERTY.test(property) && !property.startsWith('--')) return false
  const text = bare(value)
  if (OTHER_FORMS.test(text)) return true
  // A custom property can hold any word; only a colour's own is meant.
  return CSS_PROPERTY.test(property) && NAMED_WORD.test(text)
}

const LITERAL = `#[0-9a-f]{3,4}|#[0-9a-f]{6}|#[0-9a-f]{8}|(?:rgba?|hsla?|oklch|oklab|lch|lab|hwb)\\([^()'"\`$]*\\)`
/** A whole string that is a colour: `'#fff'`, `"oklch(0.5 0.1 20)"`. */
const COLOR_STRING = new RegExp(`(['"\`])(${LITERAL})\\1`, 'gi')
const IN_SCRIPT = TAKES_COLOR.replaceAll('-', '-?')
/** `fill="white"`, `style.background = 'black'`. Not `data-color="teal"`,
 *  which names one of iii's tones. */
const NAMED_GIVEN = new RegExp(`(?<![\\w-])(?!data-)${IN_SCRIPT}\\s*=\\s*\\{?\\s*(['"\`])(?:${NAMED})\\1`, 'gi')
/** `color: 'red'` in a style. In other data it can be a name of anything. */
const STYLE = /(?:\bstyle=\{\{|\bCSSProperties\s*=\s*\{)([^{}]*)\}/g
const NAMED_IN_STYLE = new RegExp(`\\b${IN_SCRIPT}['"]?\\s*:\\s*(['"\`])(?:${NAMED})\\1`, 'gi')
/** For when a token isn't there: `?? '#888'`, `('--color-ink', '#888')`. */
const FALLBACK = /(?:\?\?|\|\||['"]--[\w-]+['"]\s*,)\s*$/
const GIVEN_TO_COLOR = new RegExp(`${IN_SCRIPT}['"]?\\s*[:=]\\s*\\{?\\s*$`, 'i')

/** Drawings: a logo keeps its colours in every theme. */
const DRAWING = /(?:^|\/)(?:icons?|logos?|marks?|brands?)(?:\.\w+$|\/)/i

/** `[index]` of each colour a script writes out. */
export function drawnColors(source, file) {
  if (DRAWING.test(file)) return []
  const found = []
  for (const match of source.matchAll(COLOR_STRING)) {
    const before = source.slice(Math.max(0, match.index - 60), match.index)
    if (FALLBACK.test(before)) continue
    // `#1292` is an issue; only where a colour goes is it one.
    if (/^#\d+$/.test(match[2]) && !GIVEN_TO_COLOR.test(before)) continue
    found.push(match.index)
  }
  for (const match of source.matchAll(NAMED_GIVEN)) found.push(match.index)
  for (const style of source.matchAll(STYLE)) {
    const at = style.index + style[0].length - style[1].length - 1
    for (const match of style[1].matchAll(NAMED_IN_STYLE)) found.push(at + match.index)
  }
  return found.sort((a, b) => a - b)
}
