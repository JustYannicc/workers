/**
 * RPC adapters for the harness's per-session filesystem grant control plane
 * (`harness::filesystem::grants` / `harness::filesystem::revoke`). These are
 * user-initiated, read/revoke only: granting happens as a side effect of
 * `approval::resolve { access_duration }` on the gate, not here.
 *
 * Both functions are registered off the model catalog by the harness.
 */

import { getIiiClient } from '@/lib/iii-client'

interface FilesystemGrantsResponse {
  session_id: string
  roots: string[]
  /** Those of `roots` that hold in every session. Absent from an older harness. */
  every_session?: string[]
}

export interface GrantedDirs {
  /** Granted to this session alone. */
  session: string[]
  /** Granted to every session: the person's "always allow". */
  everySession: string[]
}

export interface ListGrantedDirsResult {
  dirs: GrantedDirs
  /** False when `harness::filesystem::grants` isn't registered. */
  supported: boolean
}

export const NO_GRANTS: GrantedDirs = { session: [], everySession: [] }

const strings = (raw: unknown): string[] =>
  Array.isArray(raw)
    ? raw.filter((r): r is string => typeof r === 'string')
    : []

function coerceGrants(raw: unknown): GrantedDirs {
  const reply = raw as Partial<FilesystemGrantsResponse> | null
  const everySession = strings(reply?.every_session)
  return {
    session: strings(reply?.roots).filter((r) => !everySession.includes(r)),
    everySession,
  }
}

export async function listGrantedDirs(
  sessionId: string,
): Promise<ListGrantedDirsResult> {
  try {
    const client = await getIiiClient()
    const raw = await client.call<FilesystemGrantsResponse>(
      'harness::filesystem::grants',
      { session_id: sessionId },
    )
    return { dirs: coerceGrants(raw), supported: true }
  } catch {
    return { dirs: NO_GRANTS, supported: false }
  }
}

export async function revokeDir(
  sessionId: string,
  root: string,
  everySession: boolean,
): Promise<GrantedDirs> {
  const client = await getIiiClient()
  const raw = await client.call<FilesystemGrantsResponse>(
    'harness::filesystem::revoke',
    {
      session_id: sessionId,
      root,
      ...(everySession ? { every_session: true } : {}),
    },
  )
  return coerceGrants(raw)
}
