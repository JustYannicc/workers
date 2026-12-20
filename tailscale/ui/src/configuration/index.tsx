// The tailscale worker's settings in the console: its egress routes first, each with its state in
// words and the exit nodes its own node sees, where Use makes one the route's first choice; then
// every other setting, drawn from the schema. Every change goes through `onChange`, so the
// console's own save writes the configuration; nothing here writes a setting itself.
import {
  Badge,
  Button,
  Card,
  CardBody,
  CardHeader,
  type ConfigFormProps,
  type ExtensionIii,
  Input,
  type JsonValue,
  SettingsSection,
  StatusDot,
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
import { useEffect, useRef, useState } from 'react'
import {
  bringIntoFocus,
  chooseFirst,
  exitNodesPath,
  fieldElement,
  names,
  phaseOf,
  type RouteExits,
  type RouteState,
} from '../egress'
import { SchemaFields } from './fields'
import { draftOf, read, resolve, type Schema, withPath } from './schema'
import { nextPort } from './validation'

type Props = ConfigFormProps & { iii: Pick<ExtensionIii, 'call'> }

/** What the route's own node says now: its state and its exit nodes. */
function useRouteLive(iii: Props['iii'], route: string) {
  const [state, setState] = useState<RouteState | null>(null)
  const [exits, setExits] = useState<RouteExits | null>(null)
  useEffect(() => {
    let live = true
    const load = async () => {
      const [nextState, nextExits] = await Promise.all([
        iii.call<RouteState>('tailscale::egress::status', { route }).catch(() => null),
        iii
          .call<RouteExits>('tailscale::egress::exit-nodes::list', { route })
          .catch((cause: unknown) => ({ exit_nodes: [], reason: errorMessage(cause) })),
      ])
      if (!live) return
      setState(nextState)
      setExits(nextExits)
    }
    void load()
    const timer = window.setInterval(() => void load(), 10_000)
    return () => {
      live = false
      window.clearInterval(timer)
    }
  }, [iii, route])
  return { state, exits }
}

function RouteSettings({
  iii,
  root,
  routeSchema,
  route,
  value,
  onChange,
  errors,
}: {
  iii: Props['iii']
  root: Schema
  routeSchema: Schema
  route: string
  value: JsonValue
  onChange: (next: JsonValue) => void
  errors?: ReadonlyMap<string, string>
}) {
  const { state, exits } = useRouteLive(iii, route)
  const path = exitNodesPath(route)
  const configured = read(value, path)
  const exitNodes = Array.isArray(configured) ? configured.filter((n): n is string => typeof n === 'string') : []
  const first = exitNodes[0] ?? ''
  const phase = phaseOf(state)
  const peers = exits?.exit_nodes ?? null
  return (
    <Card className="ts-card" data-field={`egress.routes.${route}`} data-route={route} tabIndex={-1}>
      <CardHeader className="ts-card-header">
        <span className="ts-card-title">
          <StatusDot tone={state?.up ? 'accent' : 'warn'} pulse={state?.up ?? false} />
          {route}
        </span>
        <Badge variant={phase.variant}>{phase.label}</Badge>
      </CardHeader>
      <CardBody className="ts-card-body">
        {state?.reason ? <p className="ts-note">{state.reason}</p> : null}
        <div data-field={path.join('.')} tabIndex={-1} className="ts-route-exits">
          {peers === null ? (
            <p className="ts-note">Reading the exit nodes the route's node sees…</p>
          ) : peers.length === 0 ? (
            <p className="ts-note">
              {exits?.reason ? `No exit nodes to choose from: ${exits.reason}.` : "No device on the route's tailnet offers itself as an exit node."}
            </p>
          ) : (
            <TableViewport>
              <TableFrame>
                <Table density="compact">
                  <TableHeader>
                    <TableRow>
                      <TableHead>Exit node</TableHead>
                      <TableHead>State</TableHead>
                      <TableHead className="ts-row-actions-head">
                        <span className="ts-visually-hidden">Choose</span>
                      </TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {peers.map((peer) => {
                      const chosen = first !== '' && names(peer, first)
                      return (
                        <TableRow key={peer.dns_name || peer.name}>
                          <TableCell>
                            <div className="ts-peer-name">
                              <StatusDot tone={peer.online ? 'accent' : 'ink'} />
                              <span className="ts-strong">{peer.name}</span>
                            </div>
                            {peer.dns_name && <div className="ts-mono ts-sub">{peer.dns_name}</div>}
                          </TableCell>
                          <TableCell>
                            {peer.online ? 'Online' : 'Offline'}
                            {peer.in_use ? ' · in use' : ''}
                          </TableCell>
                          <TableCell className="ts-row-actions">
                            <Button
                              variant="pill"
                              size="sm"
                              disabled={chosen}
                              aria-label={`Use ${peer.name} for ${route}`}
                              onClick={() => onChange(withPath(value, path, chooseFirst(exitNodes, peer)))}
                            >
                              {chosen ? 'Chosen' : 'Use'}
                            </Button>
                          </TableCell>
                        </TableRow>
                      )
                    })}
                  </TableBody>
                </Table>
              </TableFrame>
            </TableViewport>
          )}
        </div>
        <SchemaFields
          root={root}
          schema={routeSchema}
          value={value}
          path={['egress', 'routes', route]}
          onChange={onChange}
          errors={errors}
        />
        <div className="ts-actions">
          <Button variant="secondary" size="sm" onClick={() => onChange(withPath(value, ['egress', 'routes', route], undefined))}>
            Remove route {route}
          </Button>
        </div>
      </CardBody>
    </Card>
  )
}

/** A new route must also be editable through routes::set. Use lowercase letters, digits and `-`, starting with a letter. */
const ROUTE_NAME = /^[a-z][a-z0-9-]{0,31}$/

function AddRoute({ value, onChange }: { value: JsonValue; onChange: (next: JsonValue) => void }) {
  const [name, setName] = useState('')
  const taken = draftOf(read(value, ['egress', 'routes']))
  const port = nextPort(taken)
  const valid = ROUTE_NAME.test(name) && !Object.hasOwn(taken, name) && port !== undefined
  return (
    <div className="ts-actions">
      <p className="ts-note">The route name is its initial exit node. You can change it before saving.</p>
      <Input value={name} onChange={setName} placeholder="New route name, such as home" aria-label="New route name" />
      {name && !valid ? (
        <span role="alert" className="ts-note">
          {!ROUTE_NAME.test(name)
            ? 'Start with a lowercase letter. Use up to 32 lowercase letters, digits or dashes.'
            : Object.hasOwn(taken, name) ? 'That route already exists.' : 'No proxy port is available.'}
        </span>
      ) : null}
      <Button
        variant="secondary"
        size="sm"
        disabled={!valid}
        onClick={() => {
          if (!valid) return
          onChange(withPath(value, ['egress', 'routes', name], { exit_nodes: [name], socks5_port: port }))
          setName('')
        }}
      >
        Add route
      </Button>
    </div>
  )
}

export function TailscaleConfigForm({ iii, schema, value, onChange, errors, focusField }: Props) {
  const container = useRef<HTMLDivElement>(null)
  const root: Schema = schema ?? {}
  const egress = resolve((root.properties as Record<string, Schema> | undefined)?.egress, root).schema
  const routesSchema = resolve((egress.properties as Record<string, Schema> | undefined)?.routes, root).schema
  const routeItem = resolve(routesSchema.additionalProperties, root).schema
  const routes = Object.keys(draftOf(read(value, ['egress', 'routes']))).sort()
  const focusKey = focusField?.join('\u0000') ?? ''

  // A deep link may arrive before its route. Focus it once, when it appears.
  const focused = useRef<HTMLElement | null>(null)
  useEffect(() => {
    const el = focusKey && container.current ? fieldElement(container.current, focusKey.split('\u0000')) : null
    if (el && focused.current !== el) bringIntoFocus(el)
    focused.current = el
  })

  return (
    <div ref={container} className="ts-config">
      <SettingsSection
        data-field="egress.routes"
        title="Egress routes"
        description="Each route sends the traffic of the programs pointed at it out through its first exit node. Use makes one the route's first choice; save to apply."
      >
        {routes.length === 0 ? <p className="ts-note">No egress routes yet.</p> : null}
        {routes.map((route) => (
          <RouteSettings
            key={route}
            iii={iii}
            root={root}
            routeSchema={routeItem}
            route={route}
            value={value}
            onChange={onChange}
            errors={errors}
          />
        ))}
        <AddRoute value={value} onChange={onChange} />
      </SettingsSection>
      <SchemaFields root={root} schema={root} value={value} path={[]} onChange={onChange} errors={errors} omit={['egress.routes']} />
    </div>
  )
}
