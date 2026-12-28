/**
 * How the page stood, kept per pane through `usePaneState`: the filters and
 * the run a person opened, by id, never what it found. Read back here: the
 * browser may hold another version's shape.
 */

import { RUN_STATUSES, type RunFilters, type RunStatus } from './security-scan-data'

export interface KeptView {
  filters: RunFilters
  /** Null while the page shows the newest run by itself. */
  runId: string | null
  /** Narrow panes: the run is open, not the list. */
  detailOpen: boolean
}

export function parseView(kept: unknown): KeptView {
  const { filters, runId, detailOpen } = (kept ?? {}) as Record<string, unknown>
  const { repository, status } = (filters ?? {}) as Record<string, unknown>
  const id = typeof runId === 'string' && runId !== '' ? runId : null
  return {
    filters: {
      repository: typeof repository === 'string' ? repository : '',
      status: RUN_STATUSES.includes(status as RunStatus) ? (status as RunStatus) : '',
    },
    runId: id,
    detailOpen: id !== null && detailOpen === true,
  }
}
