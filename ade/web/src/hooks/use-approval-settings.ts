import { useCallback, useEffect, useRef, useState } from 'react'
import {
  canSeedApprovalDefaults,
  GATE_ANSWERS_MS,
  inTime,
} from '@/lib/approval-mode'
import { loadApprovalGateDefaults } from '@/lib/backend/approval-gate-config'
import {
  type ApprovalSettings,
  DEFAULT_APPROVAL_SETTINGS,
  getApprovalSettings,
  MODE_TIMEOUT_MS,
  type PermissionMode,
  addAlwaysAllow as rpcAddAlwaysAllow,
  approveAlways as rpcApproveAlways,
  removeAlwaysAllow as rpcRemoveAlwaysAllow,
  setApprovalMode,
} from '@/lib/backend/approval-settings'
import {
  isConnectionLost,
  isNotConnected,
  onEngineReturned,
} from '@/lib/engine-return'
import { errText, isFunctionNotFound } from '@/lib/errors'

/**
 * The last change of the mode out of each chat, by session; none once the gate
 * answered it, which gives what it was refused with, or null. It belongs to
 * the chat and not to a view of it: who leaves the chat and comes back while
 * one is out has their next change behind it all the same.
 */
const tails = new Map<string, Promise<unknown>>()

/** What the chat's last change was refused with, or null, once none is out. */
async function drained(sessionId: string): Promise<unknown> {
  let refusal: unknown = null
  for (let tail = tails.get(sessionId); tail; tail = tails.get(sessionId))
    refusal = await tail
  return refusal
}

/**
 * Settles once no change of the chat's mode is out, also one made meanwhile;
 * rejects when the last one was refused. Null with none out.
 */
export function modeChanges(sessionId: string): Promise<void> | null {
  if (!tails.has(sessionId)) return null
  return drained(sessionId).then((refusal) => {
    if (refusal !== null) throw refusal
  })
}

interface WaitingSend {
  retry: boolean
  resolve: () => void
  reject: (error: unknown) => void
}

interface UseApprovalSettingsResult {
  settings: ApprovalSettings
  loaded: boolean
  mode: PermissionMode | null
  loading: boolean
  settled(): Promise<void> | null
  /** Why the last change of the mode was not made; null once another is tried. */
  modeError: string | null
  /** Closes what `modeError` says. */
  dismissModeError(): void
  /** Why this console may not change the mode; null when it may. */
  lockedReason: string | null
  setMode(mode: PermissionMode): Promise<void>
  addAlwaysAllow(functionId: string): Promise<void>
  removeAlwaysAllow(functionId: string): Promise<void>
  approveAlways(functionId: string, namespace?: string): Promise<void>
}

/**
 * Per-conversation approval settings hook. Loads on mount and on session
 * change; mutators write through to the backend and refresh local state.
 *
 * Each mutator returns a Promise so callers can chain UI feedback. Errors
 * are logged, and the user-facing fallback is the prompt still appearing
 * (Manual mode default). A refused mode also goes to `modeError`: the picker
 * goes back to the mode that still holds, and the person is told why.
 * `approveAlways` rejects as well: the call it was given for keeps waiting, and
 * its card says why.
 */
export function useApprovalSettings(
  sessionId: string,
  enabled = true,
): UseApprovalSettingsResult {
  const [settings, setSettings] = useState<ApprovalSettings>(
    DEFAULT_APPROVAL_SETTINGS,
  )
  const [loaded, showLoaded] = useState(!enabled)
  const isLoaded = useRef(!enabled)
  const setLoaded = useCallback((now: boolean) => {
    isLoaded.current = now
    showLoaded(now)
  }, [])
  const [modeError, setModeError] = useState<string | null>(null)
  const [lockedReason, setLockedReason] = useState<string | null>(null)
  const activeRef = useRef(sessionId)
  const [reads, setReads] = useState(0)
  const retryDefaults = useRef(false)
  const loadedSession = useRef<string | null>(null)
  const waiting = useRef(new Set<WaitingSend>())
  const reading = useRef(false)
  const enabledNow = useRef(enabled)
  enabledNow.current = enabled
  useEffect(() => {
    const pending = waiting.current
    return () => {
      for (const send of pending) send.reject(new Error('The chat was closed.'))
      pending.clear()
    }
  }, [sessionId])
  // A read that crosses a change made here can answer with what was before it.
  const changes = useRef({ begun: 0, open: 0, owesRead: false })
  // The gate writes the whole record. Even a grant must wait for a seed.
  const seeding = useRef<Promise<unknown> | null>(null)
  const change = useCallback(async <T>(write: () => Promise<T>) => {
    const now = changes.current
    retryDefaults.current = false
    // It ends a first read that is still under way: another one finishes it.
    if (!isLoaded.current) {
      loadedSession.current = activeRef.current
      now.owesRead = true
    }
    now.begun++
    now.open++
    try {
      if (seeding.current) await seeding.current
      return await write()
    } finally {
      now.open--
      if (now.open === 0 && now.owesRead) {
        now.owesRead = false
        setReads((n) => n + 1)
      }
    }
  }, [])
  useEffect(() => {
    if (enabled) return onEngineReturned(() => setReads((n) => n + 1))
  }, [enabled])
  /** Counts the changes of the mode: only the last one's answer shows. */
  const changeRef = useRef(0)
  /** The settings the gate last answered with. */
  const heldRef = useRef(DEFAULT_APPROVAL_SETTINGS)

  useEffect(() => {
    if (activeRef.current !== sessionId) {
      heldRef.current = DEFAULT_APPROVAL_SETTINGS
      setSettings(DEFAULT_APPROVAL_SETTINGS)
    }
    activeRef.current = sessionId
    if (!enabled || loadedSession.current !== sessionId) {
      setModeError(null)
      setLockedReason(null)
    }
    if (!enabled) {
      loadedSession.current = null
      reading.current = false
      for (const send of waiting.current) send.resolve()
      waiting.current.clear()
      heldRef.current = DEFAULT_APPROVAL_SETTINGS
      setSettings(DEFAULT_APPROVAL_SETTINGS)
      setLoaded(true)
      return
    }
    void reads
    // Only an unfinished lookup can make a refresh eligible to seed.
    const known = loadedSession.current === sessionId
    const refresh = known && isLoaded.current
    if (!known) {
      reading.current = true
      retryDefaults.current = false
      loadedSession.current = null
      setLoaded(false)
    }
    let cancelled = false
    const now = changes.current
    const { begun, open } = now
    void (async () => {
      try {
        // What another view of the chat still has out counts before the read.
        if (tails.has(sessionId)) await drained(sessionId)
        const read = await getApprovalSettings(sessionId)
        if (cancelled || activeRef.current !== sessionId) return
        if (open > 0 || now.begun !== begun) {
          if (now.open > 0) now.owesRead = true
          else setReads((n) => n + 1)
          return
        }
        const first = !known || retryDefaults.current
        retryDefaults.current = false
        let next = read.settings
        let lock = read.lockedReason
        if (first && canSeedApprovalDefaults(read)) {
          let hasBegun = false
          const seed = (write: Promise<ApprovalSettings>) => {
            hasBegun = true
            const done = write.then(
              () => null,
              () => null,
            )
            seeding.current = done
            // Another view can pick a mode while this view is still starting.
            tails.set(sessionId, done)
            return write.finally(() => {
              if (seeding.current === done) seeding.current = null
              if (tails.get(sessionId) === done) tails.delete(sessionId)
            })
          }
          retryDefaults.current = true
          try {
            const deployment = await loadApprovalGateDefaults()
            if (cancelled || now.begun !== begun) return
            const checked = await getApprovalSettings(sessionId)
            if (cancelled || now.begun !== begun) return
            if (tails.has(sessionId)) {
              setReads((n) => n + 1)
              return
            }
            next = checked.settings
            lock = checked.lockedReason
            retryDefaults.current = false
            if (canSeedApprovalDefaults(checked)) {
              // Mark it before the first write. A lost answer never repeats it.
              loadedSession.current = sessionId
              if (deployment.defaultMode !== 'manual') {
                next = await seed(
                  setApprovalMode(sessionId, deployment.defaultMode),
                )
                if (cancelled || now.begun !== begun) return
              }
              for (const functionId of deployment.allowlist) {
                if (tails.has(sessionId)) break
                next = await seed(rpcAddAlwaysAllow(sessionId, functionId))
                if (cancelled || now.begun !== begun) return
              }
            }
          } catch (err) {
            if (cancelled || now.begun !== begun) return
            console.error('[approval-settings] initialization failed', err)
            if (hasBegun) {
              // The gate can have taken it: only the answer may be lost.
              const held = await getApprovalSettings(sessionId).catch(
                () => null,
              )
              if (cancelled || now.begun !== begun) return
              if (held) {
                next = held.settings
                lock = held.lockedReason
              }
            }
          }
        }
        if (tails.has(sessionId)) {
          setReads((n) => n + 1)
          return
        }
        heldRef.current = next
        setLockedReason(lock)
        setSettings(next)
        loadedSession.current = sessionId
        reading.current = false
        setLoaded(true)
        for (const send of waiting.current) send.resolve()
        waiting.current.clear()
      } catch (err) {
        if (cancelled) return
        if (refresh) {
          if (isConnectionLost(err)) setReads((n) => n + 1)
          return
        }
        // A send can retry one read started before it. A later send asks
        // afresh. An older gate keeps no mode per chat.
        reading.current = false
        for (const send of waiting.current) {
          if (isFunctionNotFound(err)) send.resolve()
          else if (send.retry) {
            send.retry = false
            continue
          } else send.reject(err)
          waiting.current.delete(send)
        }
        if (waiting.current.size || isConnectionLost(err)) {
          reading.current = true
          setReads((n) => n + 1)
        } else if (!isNotConnected(err)) {
          setLoaded(true)
          if (!isFunctionNotFound(err)) {
            console.error('[approval-settings] the mode could not be read', err)
          }
        }
      }
    })()
    return () => {
      cancelled = true
    }
  }, [sessionId, enabled, reads, setLoaded])

  const setMode = useCallback(
    (mode: PermissionMode) => {
      // Optimistic — flip the UI now so the click feels responsive even
      // when the backend round-trip is slow. Revert on failure.
      const sequence = ++changeRef.current
      const last = () =>
        activeRef.current === sessionId && changeRef.current === sequence
      setModeError(null)
      setSettings((s) => ({ ...s, mode, mode_set_at: Date.now() }))
      // One at a time: two at once could reach the gate in the other order,
      // and a read after a refusal could miss one still on its way.
      const before = tails.get(sessionId)
      // What the gate holds, not what was shown before: that can be an
      // earlier change it refused too. Its list of deciders may be new.
      const showHeld = async () => {
        const read = await getApprovalSettings(sessionId, {
          timeoutMs: MODE_TIMEOUT_MS,
        }).catch(() => null)
        if (!last()) return
        if (read) {
          heldRef.current = read.settings
          setLockedReason(read.lockedReason)
        }
        setSettings(heldRef.current)
      }
      const make = async (): Promise<unknown> => {
        await before
        // A later one is out already, from here or another view of the chat:
        // this one would only hold until that one comes.
        if (before && tails.get(sessionId) !== tail) return null
        try {
          const next = await setApprovalMode(sessionId, mode)
          if (activeRef.current === sessionId) heldRef.current = next
          if (last()) setSettings(next)
          return null
        } catch (err) {
          console.error('[approval-settings] set_mode failed', err)
          // A later change shows its own answer.
          if (last()) {
            await showHeld()
            if (last()) setModeError(errText(err))
          }
          return err
        }
      }
      const tail = change(make)
      tails.set(sessionId, tail)
      return tail.then(async () => {
        if (tails.get(sessionId) === tail) {
          tails.delete(sessionId)
          return
        }
        // Another view of the chat made a later one: this one shows that.
        if (!last()) return
        await drained(sessionId)
        await showHeld()
      })
    },
    [sessionId, change],
  )

  const dismissModeError = useCallback(() => setModeError(null), [])

  const addAlwaysAllow = useCallback(
    async (functionId: string) => {
      let previous: ApprovalSettings | null = null
      setSettings((s) => {
        previous = s
        if (s.always_allow.some((e) => e.function_id === functionId)) return s
        return {
          ...s,
          always_allow: [
            ...s.always_allow,
            {
              function_id: functionId,
              granted_at: Date.now(),
              granted_by: 'user_click',
            },
          ],
        }
      })
      try {
        const next = await change(() =>
          rpcAddAlwaysAllow(sessionId, functionId),
        )
        if (activeRef.current === sessionId) {
          heldRef.current = next
          setSettings(next)
        }
      } catch (err) {
        console.error('[approval-settings] add_always_allow failed', err)
        if (activeRef.current === sessionId && previous) {
          setSettings(previous)
        }
      }
    },
    [sessionId, change],
  )

  const removeAlwaysAllow = useCallback(
    async (functionId: string) => {
      let previous: ApprovalSettings | null = null
      setSettings((s) => {
        previous = s
        return {
          ...s,
          always_allow: s.always_allow.filter(
            (e) => e.function_id !== functionId,
          ),
        }
      })
      try {
        const next = await change(() =>
          rpcRemoveAlwaysAllow(sessionId, functionId),
        )
        if (activeRef.current === sessionId) {
          heldRef.current = next
          setSettings(next)
        }
      } catch (err) {
        console.error('[approval-settings] remove_always_allow failed', err)
        if (activeRef.current === sessionId && previous) {
          setSettings(previous)
        }
      }
    },
    [sessionId, change],
  )

  const approveAlways = useCallback(
    async (functionId: string, namespace?: string) => {
      let previous: ApprovalSettings | null = null
      setSettings((s) => {
        previous = s
        if (
          s.approved_always.some(
            (e) =>
              (e.namespace ?? null) === (namespace ?? null) &&
              e.function_id === functionId,
          )
        )
          return s
        return {
          ...s,
          approved_always: [
            ...s.approved_always,
            {
              ...(namespace !== undefined ? { namespace } : {}),
              function_id: functionId,
              granted_at: Date.now(),
              granted_by: 'user_click',
            },
          ],
        }
      })
      try {
        const next = await change(() =>
          rpcApproveAlways(sessionId, functionId, namespace),
        )
        if (activeRef.current === sessionId) {
          heldRef.current = next
          setSettings(next)
        }
      } catch (err) {
        console.error('[approval-settings] approve_always failed', err)
        if (activeRef.current === sessionId && previous) {
          setSettings(previous)
        }
        throw err
      }
    },
    [sessionId, change],
  )

  const settled = useCallback((): Promise<void> | null => {
    if (!enabledNow.current) return null
    if (activeRef.current !== sessionId) {
      return Promise.reject(new Error('The chat was closed.'))
    }
    if (isLoaded.current && loadedSession.current === sessionId) {
      const pending = modeChanges(sessionId)
      return pending && inTime(pending, GATE_ANSWERS_MS)
    }
    let send: WaitingSend
    const read = new Promise<void>((resolve, reject) => {
      send = { resolve, reject, retry: reading.current }
      waiting.current.add(send)
      if (!reading.current) {
        reading.current = true
        setReads((n) => n + 1)
      }
    })
    const held = read.then(() => {
      if (enabledNow.current) return modeChanges(sessionId) ?? undefined
    })
    return inTime(held, GATE_ANSWERS_MS).finally(() => {
      waiting.current.delete(send)
    })
  }, [sessionId])

  return {
    settings,
    loaded,
    mode:
      enabled && loaded && loadedSession.current === sessionId
        ? settings.mode
        : null,
    loading: enabled && !loaded,
    settled,
    modeError,
    dismissModeError,
    lockedReason,
    setMode,
    addAlwaysAllow,
    removeAlwaysAllow,
    approveAlways,
  }
}
