// @vitest-environment jsdom

import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, describe, expect, it } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { PageSidebar, type PageSidebarProps } from './PageSidebar'
;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

const roots: Array<{ root: Root; container: HTMLElement }> = []

function mount(props: PageSidebarProps) {
  const container = document.createElement('div')
  document.body.appendChild(container)
  const root = createRoot(container)
  roots.push({ root, container })
  const render = (next: PageSidebarProps) =>
    act(() =>
      root.render(
        <TooltipProvider delay={0}>
          <PageSidebar label="side" {...next}>
            <button type="button">inside</button>
          </PageSidebar>
        </TooltipProvider>,
      ),
    )
  render(props)
  const aside = () => container.querySelector('aside') as HTMLElement
  return { render, aside }
}

afterEach(() => {
  for (const { root, container } of roots.splice(0)) {
    act(() => root.unmount())
    container.remove()
  }
})

describe('PageSidebar expandRequest', () => {
  it('ignores its first value and expands on each new one', () => {
    const { render, aside } = mount({
      collapsible: true,
      defaultCollapsed: true,
      expandRequest: 0,
    })
    expect(aside().hasAttribute('data-collapsed')).toBe(true)
    render({ collapsible: true, defaultCollapsed: true, expandRequest: 1 })
    expect(aside().hasAttribute('data-collapsed')).toBe(false)
  })

  it('opens the drawer when the pane is narrow', () => {
    const props: PageSidebarProps = {
      narrow: true,
      narrowMode: 'drawer',
      expandRequest: 0,
    }
    const { render, aside } = mount(props)
    expect(aside().getAttribute('data-drawer')).toBe('closed')
    render({ ...props, expandRequest: 1 })
    expect(aside().getAttribute('data-drawer')).toBe('open')
  })
})

describe('PageSidebar drawer over what needs to be seen', () => {
  const props: PageSidebarProps = {
    narrow: true,
    narrowMode: 'drawer',
    expandRequest: 0,
    drawerOffsetTop: 44,
    drawerOffsetBottom: 120,
  }

  it('ends above what stands at the bottom, its scrim too', () => {
    const { render, aside } = mount(props)
    render({ ...props, expandRequest: 1 })
    expect(aside().style.getPropertyValue('--page-sidebar-drawer-bottom')).toBe(
      '120px',
    )
    const scrim = aside().querySelector('button[aria-label="close side"]')
    const content = aside()
      .querySelector('button:not([aria-label])')
      ?.closest('[tabindex="-1"]')
    for (const part of [scrim, content]) {
      expect(part?.className).toContain('top-[var(--page-sidebar-drawer-top')
      expect(part?.className).toContain(
        'bottom-[var(--page-sidebar-drawer-bottom',
      )
    }
  })

  it('closes for each new thing that waits, and opens again only when asked', () => {
    const { render, aside } = mount({ ...props, drawerYieldRequest: 0 })
    const state = () => aside().getAttribute('data-drawer')
    render({ ...props, expandRequest: 1, drawerYieldRequest: 0 })
    expect(state()).toBe('open')
    render({ ...props, expandRequest: 1, drawerYieldRequest: 1 })
    expect(state()).toBe('closed')
    render({ ...props, expandRequest: 2, drawerYieldRequest: 1 })
    expect(state()).toBe('open')
    // Drawn again with nothing new: it stays.
    render({ ...props, expandRequest: 2, drawerYieldRequest: 1 })
    expect(state()).toBe('open')
    render({ ...props, expandRequest: 2, drawerYieldRequest: 2 })
    expect(state()).toBe('closed')
  })

  it('leaves a column beside the content alone', () => {
    const beside: PageSidebarProps = {
      collapsible: true,
      drawerYieldRequest: 0,
    }
    const { render, aside } = mount(beside)
    render({ ...beside, drawerYieldRequest: 1 })
    expect(aside().hasAttribute('data-collapsed')).toBe(false)
  })
})

describe('PageSidebar collapseRequest', () => {
  it('ignores its first value and folds the column on each new one', () => {
    const props: PageSidebarProps = { collapsible: true, collapseRequest: 0 }
    const { render, aside } = mount(props)
    expect(aside().hasAttribute('data-collapsed')).toBe(false)
    render({ ...props, collapseRequest: 1 })
    expect(aside().hasAttribute('data-collapsed')).toBe(true)
    render({ ...props, collapseRequest: 1, expandRequest: 1 })
    expect(aside().hasAttribute('data-collapsed')).toBe(false)
  })

  it('closes the drawer when the pane is narrow, open and closed again', () => {
    const props: PageSidebarProps = {
      narrow: true,
      narrowMode: 'drawer',
      expandRequest: 0,
      collapseRequest: 0,
    }
    const { render, aside } = mount(props)
    render({ ...props, expandRequest: 1 })
    expect(aside().getAttribute('data-drawer')).toBe('open')
    render({ ...props, expandRequest: 1, collapseRequest: 1 })
    expect(aside().getAttribute('data-drawer')).toBe('closed')
    expect(aside().hasAttribute('data-collapsed')).toBe(true)
    render({ ...props, expandRequest: 2, collapseRequest: 1 })
    expect(aside().getAttribute('data-drawer')).toBe('open')
    render({ ...props, expandRequest: 2, collapseRequest: 2 })
    expect(aside().getAttribute('data-drawer')).toBe('closed')
  })

  it('opens the drawer below a header it must not cover', () => {
    const props: PageSidebarProps = {
      narrow: true,
      narrowMode: 'drawer',
      expandRequest: 0,
      drawerOffsetTop: 44,
    }
    const { render, aside } = mount(props)
    render({ ...props, expandRequest: 1 })
    const scrim = aside().querySelector<HTMLElement>(
      'button[aria-label="close side"]',
    )
    const panel = aside().querySelector<HTMLElement>('[tabindex="-1"][id]')
    const toggle = aside().querySelector<HTMLElement>(
      'button[aria-label="collapse side"]',
    )
    // The offset rides a CSS variable the scrim, the panel and the toggle
    // (8px lower) start from.
    expect(aside().style.getPropertyValue('--page-sidebar-drawer-top')).toBe(
      '44px',
    )
    expect(scrim?.className).toContain(
      'top-[var(--page-sidebar-drawer-top,0px)]',
    )
    expect(panel?.className).toContain(
      'top-[var(--page-sidebar-drawer-top,0px)]',
    )
    expect(toggle?.className).toContain(
      'top-[calc(var(--page-sidebar-drawer-top,0px)+0.5rem)]',
    )
  })

  it('leaves the caret where it was when the shortcut came from outside', () => {
    const outside = document.createElement('input')
    document.body.appendChild(outside)
    try {
      const props: PageSidebarProps = {
        narrow: true,
        narrowMode: 'drawer',
        expandRequest: 0,
        collapseRequest: 0,
      }
      const { render } = mount(props)
      render({ ...props, expandRequest: 1 })
      outside.focus()
      render({ ...props, expandRequest: 1, collapseRequest: 1 })
      expect(document.activeElement).toBe(outside)
    } finally {
      outside.remove()
    }
  })
})

describe('PageSidebar closeDrawerOnSelect', () => {
  const open = (closeDrawerOnSelect?: boolean) => {
    const props: PageSidebarProps = {
      narrow: true,
      narrowMode: 'drawer',
      expandRequest: 0,
      closeDrawerOnSelect,
    }
    const view = mount(props)
    view.render({ ...props, expandRequest: 1 })
    const inside = [...document.querySelectorAll('button')].find(
      (button) => button.textContent === 'inside',
    )
    act(() => inside?.click())
    return view.aside().getAttribute('data-drawer')
  }

  it('closes the drawer on a pick by default', () => {
    expect(open()).toBe('closed')
  })

  it('keeps the drawer open for a panel people work in', () => {
    expect(open(false)).toBe('open')
  })
})

describe('PageSidebar drawer without a rail', () => {
  const props: PageSidebarProps = {
    narrow: true,
    narrowMode: 'drawer',
    drawerRail: false,
    collapsedActions: <button type="button">in the rail</button>,
    expandRequest: 0,
    collapseRequest: 0,
  }

  it('leaves nothing at the edge while it is closed', () => {
    const { render, aside } = mount(props)
    expect(aside().style.width).toBe('0px')
    expect(aside().className).toContain('border-0')
    expect(aside().className).not.toMatch(/\bborder-[lr]\b/)
    expect(aside().textContent).not.toContain('in the rail')
    expect(aside().querySelector('[aria-controls]')).toBeNull()
    render({ ...props, expandRequest: 1 })
    expect(aside().getAttribute('data-drawer')).toBe('open')
    expect(aside().style.width).toBe('0px')
    expect(aside().querySelector('[aria-controls]')).not.toBeNull()
  })

  it('gives the focus back to what opened it', () => {
    const opener = document.createElement('button')
    document.body.appendChild(opener)
    const { render, aside } = mount(props)
    opener.focus()
    render({ ...props, expandRequest: 1 })
    aside().querySelector<HTMLElement>('button:not([tabindex])')?.focus()
    expect(aside().contains(document.activeElement)).toBe(true)
    render({ ...props, expandRequest: 1, collapseRequest: 1 })
    expect(document.activeElement).toBe(opener)
    opener.remove()
  })
})
