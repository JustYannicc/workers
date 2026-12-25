// @vitest-environment jsdom
import { readFileSync } from 'node:fs'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { applyDocumentTheme, repaintTheme } from '@/hooks/use-theme'
import {
  DEFAULT_APPEARANCE,
  startAppearance,
  writeAppearance,
} from '../appearance-prefs'
import { type Color, contrast, parseColor } from './color'
import { DIMMED, GLASS_INKS, glassGrounds, glassInks, MAX_GLASS } from './glass'
import { guardPalette } from './guard'
import type { Mode, Role } from './palette'
import { BUILT_IN_THEMES } from './themes'

const css = readFileSync('src/index.css', 'utf8')

/** iii's own colours for a mode, as the stylesheet has them. */
function ownLook(mode: Mode): (role: Role) => Color | null {
  const start = [...css.matchAll(/^ {2}--background: /gm)][
    mode === 'light' ? 0 : 1
  ].index
  const block = css.slice(start, css.indexOf('\n}', start))
  return (role) =>
    parseColor(new RegExp(`--${role}: ([^;]+);`).exec(block)?.[1])
}

const looks: [string, Mode, (role: Role) => Color | null][] = (
  ['light', 'dark'] as const
).flatMap((mode) => [
  [`iii ${mode}`, mode, ownLook(mode)] as const,
  ...BUILT_IN_THEMES.map(({ name, ...sides }) => {
    const { palette } = guardPalette(mode, sides[mode]?.colors ?? {})
    return [
      `${name} ${mode}`,
      mode,
      (role: Role) => parseColor(palette[role]),
    ] as const
  }),
  // The worst an agent or a file can bring: everything one colour.
  [
    `all red ${mode}`,
    mode,
    (role: Role) =>
      parseColor(
        guardPalette(mode, { background: '#5a0f0f', popover: '#5a0f0f' })
          .palette[role],
      ),
  ] as const,
]) as never

describe('a see-through menu', () => {
  it.each(looks)('reads whatever lies behind it: %s', (name, mode, read) => {
    for (let through = 5; through <= MAX_GLASS; through += 5) {
      const inks = glassInks(mode, read, through)
      const grounds = glassGrounds(mode, read, through)
      expect(inks.foreground, 'the text').toBeDefined()
      for (const [role, value] of Object.entries(inks)) {
        const ink = parseColor(value) as Color
        const worst = Math.min(...grounds.map((one) => contrast(ink, one)))
        expect(worst, `${role} at ${through} %`).toBeGreaterThanOrEqual(4.5)
      }
      // Quiet text stays quieter than the text beside it, but for a theme
      // that had no room for both.
      if (name.startsWith('all red')) continue
      const on = grounds[mode === 'dark' ? 0 : 1]
      const strong = contrast(parseColor(inks.foreground) as Color, on)
      const quiet = contrast(parseColor(inks['muted-foreground']) as Color, on)
      expect(strong / quiet, `at ${through} %`).toBeGreaterThan(1.15)
    }
  })

  it('is dimmed in the stylesheet as it is measured', () => {
    expect(css).toContain(`blur(12px) brightness(${DIMMED})`)
  })

  it('says every name again that the console writes with', () => {
    const from = css.indexOf('[data-glass] .glass {')
    const block = css.slice(from, css.indexOf('\n  }', from))
    for (const role of GLASS_INKS) {
      expect(block).toContain(`--${role}: var(--glass-${role});`)
    }
    // A name that is one of these colours, or a stronger form of one.
    const names = [
      ...css.matchAll(
        /^ {2}(--color-[a-z-]+):\s*(?:var\(\s*--([a-z-]+)|color-mix\(\s*in oklab,\s*var\(--([a-z-]+)\) (?:[6-9]\d)%,\s*var)/gm,
      ),
    ].filter(([, , plain, mixed]) =>
      (GLASS_INKS as readonly string[]).includes(plain ?? mixed),
    )
    expect(names.length).toBeGreaterThan(10)
    const surfaces = ['--color-trace-error']
    for (const [, name] of names) {
      if (!surfaces.includes(name)) expect(block).toContain(`${name}: `)
    }
  })
})

describe('the setting', () => {
  const root = document.documentElement
  let stop = () => {}
  const start = (matches: (query: string) => boolean = () => false) => {
    vi.stubGlobal('matchMedia', (query: string) => ({
      matches: matches(query),
      addEventListener: () => {},
      removeEventListener: () => {},
    }))
    root.style.setProperty('--popover', 'oklch(0.2 0 0)')
    root.style.setProperty('--foreground', 'oklch(0.985 0 0)')
    applyDocumentTheme('dark')
    stop = startAppearance(repaintTheme)
  }
  afterEach(() => {
    writeAppearance(DEFAULT_APPEARANCE)
    stop()
    localStorage.clear()
    root.removeAttribute('style')
    vi.unstubAllGlobals()
  })

  it('leaves nothing on the page while menus are solid', () => {
    start()
    expect(root.hasAttribute('data-glass')).toBe(false)
    expect(root.getAttribute('style')).not.toContain('--glass')
    writeAppearance({ glass: 20 })
    expect(root.style.getPropertyValue('--glass')).toBe('20%')
    expect(root.hasAttribute('data-glass')).toBe(true)
    writeAppearance({ glass: 0 })
    expect(root.hasAttribute('data-glass')).toBe(false)
    expect(root.getAttribute('style')).not.toContain('--glass')
  })

  it('gives way to more contrast and to less transparency', () => {
    start()
    writeAppearance({ glass: 20, contrast: 'more' })
    expect(root.hasAttribute('data-glass')).toBe(false)
    stop()
    start((query) => query.includes('reduced-transparency'))
    writeAppearance({ glass: 20, contrast: 'standard' })
    expect(root.hasAttribute('data-glass')).toBe(false)
  })

  it('is measured again for another theme, and is no change for editors', async () => {
    start()
    writeAppearance({ glass: 20, darkTheme: 'grove' })
    const grove = root.style.getPropertyValue('--glass-muted-foreground')
    writeAppearance({ darkTheme: 'iris' })
    expect(root.style.getPropertyValue('--glass-muted-foreground')).not.toBe(
      grove,
    )
    const heard = vi.fn()
    const observer = new MutationObserver(heard)
    observer.observe(root, { attributeFilter: ['data-theme'] })
    writeAppearance({ glass: 25 })
    await Promise.resolve()
    expect(heard).not.toHaveBeenCalled()
    observer.disconnect()
  })
})
