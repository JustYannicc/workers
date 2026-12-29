import type * as React from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import { Switch as FormSwitch } from '@/components/ui/Switch'
import { Switch, SwitchSizeProvider } from './switch'

describe('Switch sizes', () => {
  it('keeps its size unless a small one is asked for', () => {
    const html = renderToStaticMarkup(<Switch aria-label="Sound" />)
    expect(html).toContain('data-size="default"')
    expect(html).toContain('h-6 w-10')
    expect(html).toContain('size-5')
  })

  it('has a small one for rows of settings, larger under a finger', () => {
    const html = renderToStaticMarkup(<Switch aria-label="Sound" size="sm" />)
    expect(html).toContain('data-size="sm"')
    expect(html).toContain('h-5.5 w-9.5')
    expect(html).toContain('pointer-fine:h-4.5 pointer-fine:w-7.5')
    expect(html).not.toContain('h-6 w-10')
    expect(html).not.toContain('size-5 ')
  })

  it('goes by the place it stands in, unless it says otherwise', () => {
    const size = (node: React.ReactNode) =>
      renderToStaticMarkup(
        <SwitchSizeProvider value="sm">{node}</SwitchSizeProvider>,
      ).match(/data-size="(\w+)"/)?.[1]
    // A worker's form has the first console API, which knows no size.
    expect(size(<FormSwitch aria-label="Sound" />)).toBe('sm')
    expect(size(<Switch aria-label="Sound" />)).toBe('sm')
    expect(size(<Switch aria-label="Sound" size="default" />)).toBe('default')
  })

  it('lets the 44px touch area take the tap', () => {
    const area = renderToStaticMarkup(<Switch aria-label="Sound" />).match(
      /class="([^"]*2\.75rem[^"]*)"/,
    )
    expect(area?.[1]).toBeDefined()
    expect(area?.[1]).not.toContain('pointer-events-none')
  })
})
