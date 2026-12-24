import { useCallback, useRef, useState } from 'react'
import {
  type GrantedDirs,
  listGrantedDirs,
  NO_GRANTS,
  revokeDir as rpcRevokeDir,
} from '@/lib/backend/filesystem-grants'

interface UseFilesystemGrantsResult {
  /** Granted dirs (plain path strings — no metadata), by how far they hold. */
  grants: GrantedDirs
  /** False once a `harness::filesystem::grants` call has failed. */
  supported: boolean
  loaded: boolean
  /** Re-read from the harness. Call when the management dialog opens. */
  refresh(): Promise<void>
  /** Optimistic revoke; reverts on failure. */
  revoke(root: string, from: keyof GrantedDirs): Promise<void>
  /**
   * Locally append a freshly-granted dir without a round trip — called right
   * after a filesystem-access prompt resolves with `session`/`always` scope, so
   * the "filesystem access · N" affordance updates immediately instead of
   * waiting for the next dialog open.
   */
  addOptimistic(root: string, to: keyof GrantedDirs): void
}

const added = (grants: GrantedDirs, root: string, to: keyof GrantedDirs) =>
  grants[to].includes(root)
    ? grants
    : { ...grants, [to]: [...grants[to], root] }

/**
 * Filesystem grant management. Loads lazily —
 * callers drive `refresh()` (e.g. on dialog open) rather than the hook
 * auto-fetching on every session change, since the grants group is normally
 * hidden until the user opens the management dialog.
 */
export function useFilesystemGrants(
  sessionId: string,
): UseFilesystemGrantsResult {
  const [grants, setGrants] = useState<GrantedDirs>(NO_GRANTS)
  const [supported, setSupported] = useState(true)
  const [loaded, setLoaded] = useState(false)
  const activeRef = useRef(sessionId)
  activeRef.current = sessionId
  // Monotonic op counter: only the response to the most recently issued
  // read/write may overwrite `grants`, so a slow `refresh()` snapshot can't
  // land after a faster `revoke()` and resurrect the just-revoked folder.
  const seqRef = useRef(0)

  const refresh = useCallback(async () => {
    const forSession = sessionId
    const seq = ++seqRef.current
    const result = await listGrantedDirs(forSession)
    if (activeRef.current !== forSession || seq !== seqRef.current) return
    setGrants(result.dirs)
    setSupported(result.supported)
    setLoaded(true)
  }, [sessionId])

  const revoke = useCallback(
    async (root: string, from: keyof GrantedDirs) => {
      const forSession = sessionId
      const seq = ++seqRef.current
      setGrants((g) => ({ ...g, [from]: g[from].filter((d) => d !== root) }))
      try {
        const next = await rpcRevokeDir(
          forSession,
          root,
          from === 'everySession',
        )
        if (activeRef.current === forSession && seq === seqRef.current) {
          setGrants(next)
        }
      } catch (err) {
        console.error('[filesystem-grants] revoke failed', err)
        // Re-add only the root that failed to revoke, applied against the
        // *current* state — never overwrite with a stale pre-call snapshot,
        // which could clobber a concurrent successful revoke of another root.
        if (activeRef.current === forSession) {
          setGrants((g) => added(g, root, from))
        }
      }
    },
    [sessionId],
  )

  const addOptimistic = useCallback((root: string, to: keyof GrantedDirs) => {
    // Invalidate any in-flight refresh whose snapshot predates this grant.
    seqRef.current++
    setGrants((g) => added(g, root, to))
  }, [])

  return { grants, supported, loaded, refresh, revoke, addOptimistic }
}
