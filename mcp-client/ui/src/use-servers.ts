import type { Host, ObserveSource } from '@iii-dev/console-ui'
import { errorMessage } from '@iii-dev/console-ui/format'
import { useWorkerLive } from '@iii-dev/console-ui/hooks'
import { useMemo, useRef, useState } from 'react'
import { createApi } from './api'
import { holdSnapshot } from './presentation'
import type { EngineFunction, OpenForm, ServersList } from './types'

/** Per-tab handler id (the host namespaces it `::<browserId>`). */
const EVENTS_FN = 'iii::mcp-client-ui::events'
const SOURCES: readonly (string | ObserveSource)[] = [
  'mcp-client::on-servers-changed',
  'mcp-client::on-forms-changed',
  // Only that it was called: its event carries every function of the engine, and the page reads its own.
  { function_id: 'engine::on-functions-changed', capture: [] },
]

type Overview = string[]

export interface ServersData {
  overview: Overview | null
  fresh: boolean
  list: ServersList | null
  /** The entry's `mcpServers`, raw; null when it could not be read. */
  config: Record<string, unknown> | null
  /** Every `mcp::` function, keyed by its server segment. */
  functions: Record<string, EngineFunction[]>
  /** The tool calls that wait for a person, oldest first. */
  forms: OpenForm[]
  /** Which calls wait could not be read, and no earlier read is held. */
  formsDown: boolean
  workerDown: boolean
  configDown: boolean
  /** Why the entry could not be read. */
  configError: string | null
  /** A refresh failed and the page shows the last good read of that part. */
  stale: boolean
  loading: boolean
  error: string | null
  refresh: () => void
}

export type Snapshot = Pick<
  ServersData,
  'list' | 'config' | 'functions' | 'forms' | 'formsDown' | 'workerDown' | 'configDown' | 'configError' | 'stale'
> & { functionsDown: boolean }

/** The servers, the entry and the registered functions, re-read on every server or function change. */
export function useServers(host: Host): ServersData {
  const api = useMemo(() => createApi(host.iii), [host])
  // Configuration and login details belong to this mount alone.
  const [held, setHeld] = useState<{ order: number; snapshot: Snapshot } | null>(null)
  const order = useRef(0)
  const { data: overview, fresh, loading, error, refresh } = useWorkerLive<Overview>({
    iii: host.iii,
    sources: SOURCES,
    handlerId: EVENTS_FN,
    remember: ['mcp-client::servers::list', 'names'],
    fetch: async () => {
      const mine = ++order.current
      // Each read fails alone, and a failed one keeps its last good read. The entry's id comes from the worker,
      // so a worker never seen running leaves no entry to edit.
      const [list, config, fns, forms] = await Promise.allSettled([
        api.listServers(),
        api.readConfig(),
        api.listFunctions(),
        api.listForms(),
      ])
      const functions: Record<string, EngineFunction[]> = {}
      if (fns.status === 'fulfilled') {
        for (const fn of fns.value) (functions[fn.function_id.split('::')[1]] ??= []).push(fn)
      }
      const next = {
        list: list.status === 'fulfilled' ? list.value : null,
        config: config.status === 'fulfilled' ? config.value.mcpServers : null,
        functions,
        forms: forms.status === 'fulfilled' ? forms.value : [],
        formsDown: forms.status === 'rejected',
        workerDown: list.status === 'rejected',
        configDown: config.status === 'rejected',
        functionsDown: fns.status === 'rejected',
        configError: config.status === 'rejected' ? errorMessage(config.reason) : null,
        stale: false,
      }
      setHeld((prev) =>
        prev && prev.order > mine ? prev : { order: mine, snapshot: holdSnapshot(prev?.snapshot ?? null, next) },
      )
      if (list.status === 'rejected') throw list.reason
      return list.value.servers.map(({ name }) => name)
    },
  })
  const data = held?.snapshot
  return {
    overview,
    fresh: fresh && !data?.stale,
    list: data?.list ?? null,
    config: data?.config ?? null,
    functions: data?.functions ?? {},
    forms: data?.forms ?? [],
    formsDown: data?.formsDown ?? false,
    workerDown: data?.workerDown ?? false,
    configDown: data?.configDown ?? false,
    configError: data?.configError ?? null,
    stale: data?.stale ?? false,
    loading,
    error,
    refresh,
  }
}
