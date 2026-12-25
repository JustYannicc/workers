import { errText } from '@/lib/errors'
import { errorBody, parseProjectError } from './projects'

/** Why the harness did not hand a chat over, in its own words. */
export interface HarnessRefusal {
  code: string | null
  message: string
  /** Why, as the harness names it (`not_switchable`, `turn_running` …). */
  reason?: string
  /** The old agent's worker isn't there and nothing was touched: the same
   *  switch with `anyway` moves the chat without it. */
  workerGone?: true
  /** The harness picked for the chat's next message, when a send named
   *  another one. */
  pending?: string
}

export function harnessRefusalOf(err: unknown): HarnessRefusal {
  const parsed = parseProjectError(err)
  const body = errorBody(err)
  return {
    code: parsed?.code ?? null,
    message: parsed?.message ?? errText(err),
    ...(typeof body?.reason === 'string' ? { reason: body.reason } : {}),
    ...(body?.worker_gone === true ? { workerGone: true } : {}),
    ...(typeof body?.pending === 'string' ? { pending: body.pending } : {}),
  }
}

const HANDOVER_CODES: ReadonlySet<string | null> = new Set([
  'harness_mismatch',
  'send_stopped',
  'switch_refused',
  'target_unavailable',
  'target_cannot_switch',
  'unknown_model',
])

/** The refusal of a send that was to hand the chat over, or that named an
 *  agent the chat is not with. Nothing was written then. Null for any other
 *  failure. */
export function handoverRefusalOf(err: unknown): HarnessRefusal | null {
  const refusal = harnessRefusalOf(err)
  return HANDOVER_CODES.has(refusal.code) ? refusal : null
}
