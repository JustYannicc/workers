import type { Mode } from '../theme/palette'
import type { StyleValues } from './values'

/**
 * How the whole console looks: a few values, and for a part where values
 * aren't enough, which of its looks. What a style doesn't say stays as it is
 * without one.
 */
export interface Style {
  key: string
  title: string
  description: string
  /** The themes that go with it, by the key they are chosen with. */
  colors?: Partial<Record<Mode, string>>
  values?: StyleValues
  /** A look of the console's own for a part, by the part's id in `parts.json`. */
  parts?: Readonly<Record<string, string>>
}

/** iii's own look: every part as it is without a style. */
export const OWN_STYLE = 'ade:iii'

export const BUILT_IN_STYLES: readonly Style[] = [
  {
    key: OWN_STYLE,
    title: 'iii',
    description: 'iii as it comes: frames, lines and filled rows.',
  },
  {
    key: 'ade:calm',
    title: 'Calm',
    description:
      'Fewer frames and lines. Space makes the groups, and the chosen one is bold.',
    values: {
      'card-edge': 'transparent',
      'row-line': 'transparent',
      'group-gap': '1rem',
      'row-sm': '2rem',
      'row-md': '2rem',
      'row-lg': '2rem',
      'row-ink': 'foreground 75%',
      selected: 'transparent',
      'selected-edge': 'transparent',
      'selected-ink': 'foreground',
      'selected-weight': '600',
      'selected-tick': 'hidden',
    },
    parts: { 'console-model-picker': 'ade:iii' },
  },
  {
    // The sizes and the marks of T3 Code's own menus, selects and sidebar (see
    // `ade/NOTICE`).
    key: 'ade:t3-code',
    title: 'T3 Code',
    description: 'Lower rows, and a soft fill for the chosen one.',
    values: {
      'row-sm': '1.75rem',
      'row-md': '2rem',
      'row-lg': '1.75rem',
      'row-gap': '0.125rem',
      selected: 'foreground 8%',
      'selected-hover': 'foreground 11%',
      'selected-edge': 'transparent',
      'selected-weight': '500',
    },
    parts: { 'console-model-picker': 'ade:t3' },
  },
]
