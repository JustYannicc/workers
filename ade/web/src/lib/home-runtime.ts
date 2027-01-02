import { fetchRuntime } from './runtime-info'

/** What the ADE worker that serves this page says about itself on `/runtime`. */
export interface HomeRuntime {
  /** The engine its `/ws` forwards to. */
  engineUrl?: string
  /** The ADE's own version; older ones don't say. */
  adeVersion?: string
}

let answer: Promise<HomeRuntime> | null = null

const text = (value: unknown) =>
  typeof value === 'string' && value ? value : undefined

/** Read once per page, and again after a failure: an error answer is one too. */
export function fetchHomeRuntime(): Promise<HomeRuntime> {
  if (!answer) {
    answer = fetchRuntime()
      .then((r) => {
        if (!r.ok) throw new Error(`/runtime answered ${r.status}`)
        return r.value
      })
      .then((v: { engine_url?: unknown; version?: unknown }) => ({
        engineUrl: text(v.engine_url),
        adeVersion: text(v.version),
      }))
      .catch(() => {
        answer = null
        return {}
      })
  }
  return answer
}
