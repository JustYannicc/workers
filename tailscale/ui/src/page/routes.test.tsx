// @vitest-environment jsdom

import type { PageRenderProps } from '@iii-dev/console-ui'
import { act, type HTMLAttributes, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { RoutesSection, routeFocusOf } from './routes'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true

const { pass } = vi.hoisted(() => ({
  pass: ({ children, ...props }: HTMLAttributes<HTMLDivElement>) => <div {...props}>{children}</div>,
}))

vi.mock('@iii-dev/console-ui', () => ({
  Badge: ({ children }: { children: ReactNode }) => <span>{children}</span>,
  Card: pass,
  CardBody: pass,
  CardHeader: pass,
  Chip: ({ children }: { children: ReactNode }) => <span>{children}</span>,
  EmptyState: ({ title }: { title: string }) => <p>{title}</p>,
  IconButton: ({ children, label, onClick }: { children: ReactNode; label: string; onClick: () => void }) => (
    <button type="button" aria-label={label} onClick={onClick}>
      {children}
    </button>
  ),
  Skeleton: () => <span />,
  StatusDot: () => <span />,
  StatusPanel: ({ headline }: { headline: ReactNode }) => <div role="alert">{headline}</div>,
  Table: pass,
  TableBody: pass,
  TableCell: pass,
  TableFrame: pass,
  TableHead: pass,
  TableHeader: pass,
  TableRow: pass,
  TableViewport: pass,
}))

// egress::routes::list and egress::exit-nodes::list as the worker shapes them.
const route = (name: string) => ({
  route: name,
  exit_nodes: ['exit-a'],
  on_down: 'fail-closed',
  proxy: 'socks5h://127.0.0.1:1055',
  tag: 'tag:egress',
  state: { up: true, state: 'up', exit_node: { name: 'exit-a', online: true, in_use: true } },
})
const call = vi.fn(async (id: string) => {
  if (id === 'tailscale::egress::routes::list') return { routes: [route('home'), route('office')] }
  return { exit_nodes: [], reason: 'the route\'s node is not running yet' }
}) as unknown as <T>(fn: string, payload?: Record<string, unknown>) => Promise<T>

let root: Root | undefined
let host: HTMLElement | undefined

async function mount(focus: { id: number; route: string | null } | null, id: string | null = 'tailscale') {
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
  await act(async () => root!.render(<RoutesSection call={call} configurationId={id} focus={focus} />))
  await act(async () => {
    await Promise.resolve()
  })
}

afterEach(() => {
  act(() => root?.unmount())
  host?.remove()
})

describe('the Egress routes section', () => {
  it("panelContext's route is brought into focus", async () => {
    const event: PageRenderProps['panelContext'] = { id: 7, pageId: 'tailscale', context: { section: 'egress-routes', route: 'office' } }
    const focus = routeFocusOf(event)
    expect(focus).toEqual({ id: 7, route: 'office' })
    await mount(focus)
    expect((document.activeElement as HTMLElement).dataset.route).toBe('office')
  })

  it('a context for another section, or none, asks nothing', () => {
    expect(routeFocusOf(undefined)).toBeNull()
    expect(routeFocusOf({ id: 1, pageId: 'tailscale', context: {} })).toBeNull()
    expect(routeFocusOf({ id: 2, pageId: 'tailscale', context: { section: 'devices' } })).toBeNull()
    expect(routeFocusOf({ id: 3, pageId: 'tailscale', context: { section: 'egress-routes' } })).toEqual({ id: 3, route: null })
  })

  it('never guesses a settings link if the configuration lookup failed', async () => {
    await mount(null, null)
    expect(host!.querySelector('a')).toBeNull()
  })

  it('encodes a renamed configuration entry', async () => {
    await mount(null, 'second/worker')
    expect(host!.querySelector('a')?.getAttribute('href')).toBe('#/configuration/workers/second%2Fworker/egress/routes/home/exit_nodes')
  })

  it('each card links to where its exit node is chosen, and offers no Use of its own', async () => {
    await mount(null)
    const links = [...host!.querySelectorAll<HTMLAnchorElement>('a')].map((a) => a.getAttribute('href'))
    expect(links).toEqual([
      '#/configuration/workers/tailscale/egress/routes/home/exit_nodes',
      '#/configuration/workers/tailscale/egress/routes/office/exit_nodes',
    ])
    expect(host!.textContent).not.toContain('Use')
  })
})
