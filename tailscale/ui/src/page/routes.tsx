import {
  Badge,
  type PanelContextEvent,
  Card,
  CardBody,
  CardHeader,
  Chip,
  EmptyState,
  IconButton,
  Skeleton,
  StatusDot,
  StatusPanel,
  Table,
  TableBody,
  TableCell,
  TableFrame,
  TableHead,
  TableHeader,
  TableRow,
  TableViewport,
} from '@iii-dev/console-ui'
import { errorMessage } from '@iii-dev/console-ui/format'
import { ExternalLink, RefreshCw, Route as RouteIcon } from 'lucide-react'
import { useCallback, useEffect, useRef, useState } from 'react'
import { bringIntoFocus, exitNodesPath, names, phaseOf, type RouteExits, type RouteState, settingsHash } from '../egress'

type RouteSummary = {
  route: string
  exit_nodes: string[]
  on_down: 'fail-closed' | 'fail-over'
  proxy: string
  tag: string
  account?: string | null
  state?: RouteState | null
}

type Call = <T>(fn: string, payload?: Record<string, unknown>, timeoutMs?: number) => Promise<T>

/** A request to bring one route into view: from `host.panels.open`, its `id` new on every open. */
export type RouteFocus = { id: number; route: string | null }

/**
 * What `host.panels.open({ pageId: 'tailscale', context })` asks this page for:
 * `{ section: 'egress-routes', route?: '<route>' }` opens the egress routes, with that route's
 * card in view.
 */
export function routeFocusOf(event: PanelContextEvent | undefined): RouteFocus | null {
  const context = event?.context
  if (!event || !context || typeof context !== 'object' || Array.isArray(context)) return null
  if (context.section !== 'egress-routes') return null
  return { id: event.id, route: typeof context.route === 'string' ? context.route : null }
}


function RouteCard({ route, exits, settingsLink }: { route: RouteSummary; exits: RouteExits | null; settingsLink: string | null }) {
  const peers = exits?.exit_nodes ?? null
  const state = route.state ?? null
  const phase = phaseOf(state)
  const first = route.exit_nodes[0] ?? ''
  return (
    <Card className="ts-card" data-route={route.route} tabIndex={-1}>
      <CardHeader className="ts-card-header">
        <span className="ts-card-title">
          <StatusDot tone={state?.up ? 'accent' : 'warn'} pulse={state?.up ?? false} />
          {route.route}
        </span>
        <Badge variant={phase.variant}>{phase.label}</Badge>
      </CardHeader>
      <CardBody className="ts-card-body">
        {state?.reason ? <p className="ts-note">{state.reason}</p> : null}
        <dl className="ts-facts ts-facts-grid">
          <div>
            <dt>Exit node in use</dt>
            <dd>{state?.exit_node?.in_use ? state.exit_node.name : 'none'}</dd>
          </div>
          <div>
            <dt>When it is down</dt>
            <dd>{route.on_down === 'fail-over' ? 'Moves to the next exit node' : 'Traffic stops'}</dd>
          </div>
          <div>
            <dt>Proxy</dt>
            <dd className="ts-mono">{route.proxy}</dd>
          </div>
          <div>
            <dt>Tag</dt>
            <dd className="ts-mono">{route.tag}</dd>
          </div>
          <div>
            <dt>Tailscale account</dt>
            <dd>{route.account ?? 'This worker\'s own'}</dd>
          </div>
        </dl>
        {peers === null ? (
          <div className="ts-skeletons" aria-busy="true" role="status" aria-label="Loading exit nodes">
            <Skeleton className="ts-skeleton" />
          </div>
        ) : peers.length === 0 ? (
          <p className="ts-note">{exits?.reason ? `No exit nodes to choose from: ${exits.reason}.` : "No device on the route's tailnet offers itself as an exit node."}</p>
        ) : (
          <TableViewport>
            <TableFrame>
              <Table density="compact">
                <TableHeader>
                  <TableRow>
                    <TableHead>Exit node</TableHead>
                    <TableHead>State</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {peers.map((peer) => {
                    const chosen = names(peer, first)
                    const inUse = peer.in_use
                    return (
                      <TableRow key={peer.dns_name || peer.name}>
                        <TableCell>
                          <div className="ts-peer-name">
                            <StatusDot tone={peer.online ? 'accent' : 'ink'} />
                            <span className="ts-strong">{peer.name}</span>
                            {inUse && <Chip tone="accent">in use</Chip>}
                            {chosen && !inUse && <Chip tone="neutral">chosen</Chip>}
                          </div>
                          {peer.dns_name && <div className="ts-mono ts-sub">{peer.dns_name}</div>}
                        </TableCell>
                        <TableCell>{peer.online ? 'Online' : 'Offline'}</TableCell>
                      </TableRow>
                    )
                  })}
                </TableBody>
              </Table>
            </TableFrame>
          </TableViewport>
        )}
        {settingsLink ? (
          <div className="ts-actions">
            <a className="ts-link" href={settingsLink}>
              <ExternalLink size={16} />
              Choose its exit node in the worker's settings
            </a>
          </div>
        ) : null}
      </CardBody>
    </Card>
  )
}

/**
 * One card per egress route: its state in words and the exit nodes its own node sees, live, with
 * a link to where its exit node is chosen (the worker's settings). `focus` brings one route's
 * card into view, each time its `id` changes.
 */
export function RoutesSection({ call, configurationId, focus }: { call: Call; configurationId: string | null; focus?: RouteFocus | null }) {
  const [routes, setRoutes] = useState<RouteSummary[] | null>(null)
  const [exits, setExits] = useState<Record<string, RouteExits>>({})
  const [error, setError] = useState<string | null>(null)
  const container = useRef<HTMLDivElement>(null)

  const load = useCallback(async () => {
    try {
      const listed = await call<{ routes: RouteSummary[] }>('tailscale::egress::routes::list')
      setRoutes(listed.routes)
      setError(null)
      // Each route's exit nodes come from its own node, on its own account's tailnet.
      const read = await Promise.all(
        listed.routes.map(async (route) => {
          try {
            return [route.route, await call<RouteExits>('tailscale::egress::exit-nodes::list', { route: route.route })] as const
          } catch (cause) {
            return [route.route, { exit_nodes: [], reason: errorMessage(cause) }] as const
          }
        }),
      )
      setExits(Object.fromEntries(read))
    } catch (cause) {
      setError(errorMessage(cause))
    }
  }, [call])

  useEffect(() => {
    void load()
    const timer = window.setInterval(() => void load(), 10_000)
    return () => window.clearInterval(timer)
  }, [load])

  // Once per request, as soon as the cards are there: the named route's card, else the section.
  const done = useRef<number | null>(null)
  useEffect(() => {
    if (!focus || done.current === focus.id || routes === null || !container.current) return
    const card = [...container.current.querySelectorAll<HTMLElement>('[data-route]')].find((el) => el.dataset.route === focus.route)
    bringIntoFocus(card ?? container.current)
    done.current = focus.id
  }, [focus, routes])

  return (
    <div ref={container} className="ts-section" data-section="egress-routes" tabIndex={-1}>
      <div className="ts-actions ts-routes-head">
        <p className="ts-note">Each route sends the traffic of the programs pointed at it out through its exit node, chosen in the worker's settings. It fails closed: while that node is down, nothing leaves directly.</p>
        <IconButton label="Reload routes" variant="ghost" onClick={() => void load()}>
          <RefreshCw size={16} />
        </IconButton>
      </div>
      {error && <StatusPanel variant="alert" headline="Egress routes" detail={error} />}
      {routes === null ? (
        <div className="ts-skeletons" aria-busy="true" role="status" aria-label="Loading routes">
          <Skeleton className="ts-skeleton" />
          <Skeleton className="ts-skeleton" />
        </div>
      ) : routes.length === 0 ? (
        <EmptyState icon={RouteIcon} title="No egress routes" description="A route is a setting of this worker (egress.routes)." />
      ) : (
        routes.map((route) => (
          <RouteCard
            key={route.route}
            route={route}
            exits={exits[route.route] ?? null}
            settingsLink={configurationId ? settingsHash(configurationId, exitNodesPath(route.route)) : null}
          />
        ))
      )}
    </div>
  )
}
