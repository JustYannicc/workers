/**
 * The device page (terminal/instrument archetype): a rail with the devices of
 * every device worker that answers, iOS simulators and Android emulators
 * alike, beside one live phone. It is read again on every `on-device-changed`
 * event (so what Xcode or a terminal starts appears too); the stage shows the
 * chosen device with its controls and media. Under the narrow threshold it
 * becomes a drill-in: list, then the phone with a labelled back action.
 */

import {
  EmptyState,
  Eyebrow,
  type Host,
  IconButton,
  List,
  ListGroup,
  ListGroupLabel,
  ListItem,
  PageBody,
  PageHeader,
  PageMain,
  type PageRenderProps,
  PageShell,
  PageSidebar,
  Selector,
  Skeleton,
  LiveBadge,
  StatusDot,
  StatusPanel,
} from '@iii-dev/console-ui'
import { useContainerNarrow, usePaneState, useWorkerLive } from '@iii-dev/console-ui/hooks'
import { HardDrive, Plus, Smartphone } from '@iii-workers/icons'
import { useEffect, useMemo, useRef, useState } from 'react'
import {
  DEFAULT_TENANT,
  type Device,
  DeviceApi,
  deviceKey,
  fnId,
  isBooted,
  ON_DEVICE_CHANGED,
  parseDeviceKey,
  runtimeLabel,
  type WorkerId,
  WORKERS,
} from '../lib/api'
import { whenWorkersChange } from '../lib/arrivals'
import { anyArrived, type Devices, NOTHING, readDevices } from '../lib/devices'
import { CreateDeviceDialog } from './CreateDevice'
import { Stage } from './Stage'
import { StorageDialog } from './Storage'

/** What an older page kept, and other workers' panel links send: a bare udid. */
function chosenKey(kept: string | null, tenant: string) {
  if (!kept) return null
  return kept.includes('/') ? kept : deviceKey('ios-simulator', tenant, kept)
}

function deviceDot(d: Device) {
  if (d.recording) return <StatusDot tone="alert" pulse aria-hidden />
  if (isBooted(d)) return <StatusDot tone="ok" pulse={d.streaming} aria-hidden />
  if (d.state === 'Booting' || d.state === 'Shutting Down') return <StatusDot tone="warn" pulse aria-hidden />
  return <StatusDot tone="ink" aria-hidden />
}

/** A worker that starts tells nobody of its devices: look when one arrives. */
function useArrivals(host: Host, missing: readonly WorkerId[], refresh: () => void) {
  const awaited = missing.join(' ')
  useEffect(() => {
    if (!awaited) return
    return whenWorkersChange(host, 'arrivals', () => {
      void anyArrived(host.iii, awaited.split(' ') as WorkerId[]).then((arrived) => arrived && refresh())
    })
  }, [host, awaited, refresh])
}

export function DevicesPage({
  host,
  title,
  shows,
  panelSide = 'left',
  onRequestClose,
  paneId,
  tabId,
  panelContext,
  commands,
}: { host: Host; title: string; shows: readonly WorkerId[] } & Partial<PageRenderProps>) {
  const pane = paneId || tabId || 'default'
  const [tenant, setTenant] = usePaneState(`ios-simulator:${pane}:tenant`, DEFAULT_TENANT)
  const [kept, setSelected] = usePaneState<string | null>(`ios-simulator:${pane}:udid`, null)
  const [drilled, setDrilled] = useState(false)
  const [creating, setCreating] = useState(false)
  const [storage, setStorage] = useState(false)
  const [tenants, setTenants] = useState<string[]>([DEFAULT_TENANT])
  const [tenantQuery, setTenantQuery] = useState('')
  const selected = chosenKey(kept, tenant)
  const ios = useMemo(() => new DeviceApi(host.iii, 'ios-simulator', tenant), [host, tenant])
  const { ref, narrow } = useContainerNarrow()

  const last = useRef<{ tenant: string; found: Devices } | null>(null)
  const { data, loading, error, live, refresh } = useWorkerLive({
    iii: host.iii,
    sources: shows.map((worker) => ({
      function_id: fnId(worker, ON_DEVICE_CHANGED),
      filters: { 'input.tenant': { $eq: tenant } },
    })),
    fetch: async () => {
      const before = last.current?.tenant === tenant ? last.current.found : NOTHING
      const found = await readDevices(host.iii, tenant, shows, before)
      last.current = { tenant, found }
      return found
    },
    handlerId: 'iii::device-ui::devices',
  })
  const { devices, problems, workers, missing } = data ?? NOTHING
  const hasIos = workers.includes('ios-simulator')
  useArrivals(host, missing, refresh)

  // The observer follows the tenant; the list must too.
  // biome-ignore lint/correctness/useExhaustiveDependencies: refresh on tenant change only
  useEffect(() => refresh(), [tenant])

  useEffect(() => {
    void ios
      .tenants()
      .then((list) => setTenants(list.includes(tenant) ? list : [...list, tenant].sort()))
      .catch(() => {})
  }, [ios, tenant])

  // host.panels.open({ context: { worker?, tenant?, udid } }) — e.g. from a chat card.
  const appliedContext = useRef(0)
  useEffect(() => {
    if (!panelContext || panelContext.id === appliedContext.current) return
    appliedContext.current = panelContext.id
    const ctx = panelContext.context as { worker?: unknown; tenant?: unknown; udid?: unknown } | null
    const asked = typeof ctx?.tenant === 'string' ? ctx.tenant : tenant
    if (typeof ctx?.tenant === 'string') setTenant(asked)
    if (typeof ctx?.udid === 'string') {
      const worker = WORKERS.find((id) => id === ctx.worker) ?? 'ios-simulator'
      setSelected(deviceKey(worker, asked, ctx.udid))
      setDrilled(true)
    }
  }, [panelContext, tenant, setTenant, setSelected])

  const keyOf = (d: Device) => deviceKey(d.worker, tenant, d.udid)
  const device = devices.find((d) => keyOf(d) === selected) ?? null
  const worker: WorkerId | undefined = device?.worker
  const api = useMemo(() => (worker ? new DeviceApi(host.iii, worker, tenant) : null), [host, worker, tenant])
  // A deleted or foreign selection falls back to the first booted device.
  useEffect(() => {
    if (loading || devices.length === 0 || device) return
    // Its worker is restarting or failing: the device comes back with it.
    const its = selected ? parseDeviceKey(selected).worker : null
    if (its && (missing.includes(its) || problems.some((p) => p.worker === its))) return
    const first = devices.find(isBooted) ?? devices[0]
    setSelected(deviceKey(first.worker, tenant, first.udid))
  }, [loading, devices, device, selected, missing, problems, tenant, setSelected])

  const iosRef = useRef(hasIos)
  iosRef.current = hasIos
  useEffect(
    () =>
      commands?.register([
        {
          id: 'new-simulator',
          title: 'New simulator',
          keywords: ['create', 'iphone', 'device'],
          enabled: () => iosRef.current,
          run: () => setCreating(true),
        },
      ]),
    [commands],
  )

  const booted = devices.filter(isBooted)
  const others = devices.filter((d) => !isBooted(d))
  const showRail = !narrow || !drilled || !device
  const showStage = !narrow || (drilled && device !== null)

  const open = (key: string) => {
    setSelected(key)
    setDrilled(true)
  }

  const row = (d: Device) => (
    <ListItem
      key={keyOf(d)}
      selected={keyOf(d) === selected}
      aria-current={keyOf(d) === selected ? 'true' : undefined}
      leading={<Smartphone size={16} aria-hidden />}
      label={d.name}
      description={[runtimeLabel(d.runtime), d.state, d.used_by?.chat.name].filter(Boolean).join(' · ')}
      trailing={deviceDot(d)}
      onClick={() => open(keyOf(d))}
    />
  )

  return (
    <PageShell className="ios-ui-shell" ref={ref}>
      <PageHeader
        icon={<Smartphone size={16} aria-hidden />}
        title={title}
        description={tenant === DEFAULT_TENANT ? 'On the machine that runs their worker' : `Tenant ${tenant}`}
        actions={
          <>
            {devices.length > 0 ? (
              <IconButton label="What the devices take" onClick={() => setStorage(true)}>
                <HardDrive size={16} aria-hidden />
              </IconButton>
            ) : null}
            <LiveBadge live={live} />
          </>
        }
        onClose={onRequestClose}
      />
      <PageBody side={panelSide} className="ios-ui-body">
        {showRail ? (
          <PageSidebar
            label={title}
            side={panelSide}
            narrow={narrow}
            collapsible
            resizable
            defaultWidth={280}
            storageKey="ios-simulator:rail"
            header={
              <div className="ios-ui-rail-head">
                <Eyebrow as="span">devices</Eyebrow>
                {hasIos ? (
                  <IconButton label="New simulator" onClick={() => setCreating(true)}>
                    <Plus size={16} aria-hidden />
                  </IconButton>
                ) : null}
              </div>
            }
          >
            {hasIos || tenant !== DEFAULT_TENANT ? (
              <div className="ios-ui-tenant">
                <Selector
                  aria-label="Tenant"
                  value={tenant}
                  options={tenants.map((t) => ({
                    value: t,
                    label: t,
                    description: t === DEFAULT_TENANT ? 'This Mac' : undefined,
                  }))}
                  onChange={(next) => {
                    setTenant(next)
                    setSelected(null)
                  }}
                  query={tenantQuery}
                  onQueryChange={setTenantQuery}
                  onCreate={(name) => {
                    const slug = name.trim().toLowerCase()
                    if (!/^[a-z0-9][a-z0-9_-]{0,62}$/.test(slug)) return
                    setTenants((list) => (list.includes(slug) ? list : [...list, slug].sort()))
                    setTenant(slug)
                    setSelected(null)
                  }}
                  createOptionLabel={(q) => `Use tenant "${q.trim().toLowerCase()}"`}
                  searchPlaceholder="Find or add a tenant"
                />
              </div>
            ) : null}
            <div className="ios-ui-rail-scroll">
              {problems.map((p) => (
                <StatusPanel key={p.worker} variant="alert" role="alert" headline={p.headline} detail={p.detail} />
              ))}
              {error ? (
                <StatusPanel variant="alert" role="alert" headline="Could not list the devices" detail={error} />
              ) : loading && devices.length === 0 ? (
                <div className="ios-ui-skeletons" aria-busy="true">
                  <Skeleton className="ios-ui-skeleton-row" />
                  <Skeleton className="ios-ui-skeleton-row" />
                  <Skeleton className="ios-ui-skeleton-row" />
                </div>
              ) : devices.length === 0 ? (
                problems.length === workers.length && workers.length > 0 ? null : (
                  <EmptyState
                    compact
                    icon={Smartphone}
                    title={workers.length > 0 ? 'No devices' : 'Nothing answers'}
                    description={
                      workers.length === 0
                        ? "The devices' worker isn't running."
                        : tenant !== DEFAULT_TENANT
                          ? `Tenant ${tenant} has no simulators yet.`
                          : hasIos
                            ? 'Create one, or install a runtime in Xcode.'
                            : "Make a virtual device in Android Studio's Device Manager."
                    }
                    action={hasIos ? { label: 'New simulator', onClick: () => setCreating(true) } : undefined}
                  />
                )
              ) : (
                <List>
                  {booted.length > 0 ? (
                    <ListGroup>
                      <ListGroupLabel>Running</ListGroupLabel>
                      {booted.map(row)}
                    </ListGroup>
                  ) : null}
                  {others.length > 0 ? (
                    <ListGroup>
                      <ListGroupLabel>Shut down</ListGroupLabel>
                      {others.map(row)}
                    </ListGroup>
                  ) : null}
                </List>
              )}
            </div>
          </PageSidebar>
        ) : null}
        {showStage ? (
          <PageMain className="ios-ui-main">
            {device && api ? (
              <Stage
                key={keyOf(device)}
                host={host}
                api={api}
                device={device}
                commands={commands}
                onBack={narrow ? () => setDrilled(false) : undefined}
                onDeleted={() => setSelected(null)}
              />
            ) : (
              <EmptyState
                icon={Smartphone}
                title="Pick a device"
                description="Choose one on the left to watch and drive it live."
              />
            )}
          </PageMain>
        ) : null}
      </PageBody>
      <StorageDialog host={host} workers={workers} tenant={tenant} open={storage} onOpenChange={setStorage} />
      <CreateDeviceDialog
        api={ios}
        open={creating}
        onOpenChange={setCreating}
        onCreated={(udid) => {
          open(deviceKey('ios-simulator', tenant, udid))
          refresh()
        }}
      />
    </PageShell>
  )
}
