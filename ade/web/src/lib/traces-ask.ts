import { type TracesViewState, viewConfigEquals } from '@iii-dev/traces-ui'
import type { TracesFilter } from './traces-ask-context'

export {
  parseTracesFilter,
  type TracesAsk,
  TracesAsksContext,
  type TracesFilter,
  tracesAsksOf,
  withoutTracesAsk,
} from './traces-ask-context'

const MINUTE = 60_000

/** Whether it only opens a trace, over the list as the person has it. */
export const opensOnly = (filter: TracesFilter): boolean =>
  Object.keys(filter).every((name) => name === 'trace_id')

/** Traces as `filter` wants it, over the person's `own` (undefined: as Traces
    opens by itself). A trace alone hides nothing: the list stays theirs. */
export function tracesStateFor(
  filter: TracesFilter,
  own: TracesViewState | undefined,
): TracesViewState {
  const { trace_id: trace } = filter
  const nothingHidden = opensOnly(filter)
  if (nothingHidden && own) return { ...own, trace }
  return {
    list: {
      groupBy: 'none',
      hiddenFunctions: [],
      label: { mode: 'function' },
      filters: {
        status: filter.status ?? null,
        workerName: filter.worker,
        operationName: filter.operation,
        timeRangeMs: filter.last_minutes ? filter.last_minutes * MINUTE : null,
      },
    },
    ...(nothingHidden ? {} : { viewId: null }),
    search: filter.search ?? '',
    detail: own?.detail ?? 'timeline',
    ...(trace ? { trace } : {}),
  }
}

/** The part of `filter` that `state` still has. */
export function whatIsLeft(
  filter: TracesFilter,
  { list: { filters }, search, trace }: TracesViewState,
): TracesFilter {
  const now: TracesFilter = {
    search,
    status: filters.status ?? undefined,
    worker: filters.workerName,
    operation: filters.operationName,
    last_minutes: (filters.timeRangeMs ?? 0) / MINUTE,
    trace_id: trace ?? undefined,
  }
  return Object.fromEntries(
    Object.entries(filter).filter(
      ([name, value]) => now[name as keyof TracesFilter] === value,
    ),
  )
}

function lastMinutes(minutes: number): string {
  const [count, unit] =
    minutes >= 2880 && minutes % 1440 === 0
      ? [minutes / 1440, 'day']
      : minutes % 60 === 0
        ? [minutes / 60, 'hour']
        : [minutes, 'minute']
  return count === 1 ? `last ${unit}` : `last ${count} ${unit}s`
}

/** What a filter shows, in the page's words. What the agent wrote stands by
    itself, so that it can't pass for more of them. */
export function describeTracesFilter(
  filter: TracesFilter,
): { words: string; text?: string }[] {
  const { status, last_minutes, worker, operation, search, trace_id } = filter
  return [
    status && { words: `status ${status}` },
    last_minutes && { words: lastMinutes(last_minutes) },
    worker && { words: 'worker', text: worker },
    operation && { words: 'operation', text: operation },
    search && { words: 'search', text: search },
    trace_id && { words: `trace ${trace_id.slice(0, 8)}` },
  ].filter((part) => typeof part === 'object')
}

/** Whether a person changed what the list shows, from one state to the next.
    The page itself puts a saved view on. Opening a trace is no change: finding
    one is what the list is for. */
export function changedByHand(
  before: TracesViewState,
  after: TracesViewState,
): boolean {
  if (after.allSessionsFor !== before.allSessionsFor) return true
  if (after.search !== before.search) return true
  if (before.viewId !== undefined && after.viewId !== before.viewId) return true
  return (
    (after.viewId === null || after.modified === true) &&
    !viewConfigEquals(after.list, before.list)
  )
}
