import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from 'react'
import {
  approvalModeSettled,
  approvalStateOf,
  changeAllowlist,
  pickApprovalMode,
  rereadApprovalMode,
  watchApprovalState,
} from '@/lib/approval-mode'
import {
  type AlwaysAllowEntry,
  type ApprovalSettings,
  onApprovalSettingsChanged,
  type PermissionMode,
  addAlwaysAllow as rpcAddAlwaysAllow,
  approveAlways as rpcApproveAlways,
  removeAlwaysAllow as rpcRemoveAlwaysAllow,
} from '@/lib/backend/approval-settings'
import { errText, isUnanswered } from '@/lib/errors'

/** The waits between reads the gate did not answer; the last one repeats. */
const RETRY_MS = [1_000, 2_000, 5_000, 10_000]

const retryAfter = (tries: number) =>
  RETRY_MS[Math.min(tries, RETRY_MS.length - 1)]

/** What became of the last pick, when it did not simply take effect. */
export type ModeNotice =
  | { kind: 'refused'; reason: string }
  | { kind: 'unanswered'; asked: PermissionMode }
  | { kind: 'late'; mode: PermissionMode }

interface UseApprovalSettingsResult {
  settings: ApprovalSettings
  /** The mode the gate has, or the one just picked; absent while nobody
      knows it. */
  mode: PermissionMode | undefined
  /** It is being read right now. */
  loading: boolean
  /** What a message waits for (`approvalModeSettled`); null when nothing. */
  settled(): Promise<void> | null
  /** Why this console may not change the mode; null when it may. */
  lockedReason: string | null
  /** Speaks of the mode that shows: only for show while there is one. */
  modeNotice: ModeNotice | null
  dismissModeNotice(): void
  setMode(mode: PermissionMode): Promise<void>
  addAlwaysAllow(functionId: string): Promise<void>
  removeAlwaysAllow(functionId: string): Promise<void>
  approveAlways(functionId: string, namespace?: string): Promise<void>
}

const byPerson = (
  functionId: string,
  namespace?: string,
): AlwaysAllowEntry => ({
  ...(namespace !== undefined ? { namespace } : {}),
  function_id: functionId,
  granted_at: Date.now(),
  granted_by: 'user_click',
})

/**
 * The chat's permission mode and allowlist (`lib/approval-mode`). `enabled` is
 * false on an engine without the approval gate: then there is no mode, and
 * nothing to wait for.
 *
 * Each change shows at once. One the gate does not take is logged and said
 * (`modeNotice`), and what the gate has is read again. So it is whenever the
 * gate says that the settings changed, by whomever. A read that fails is
 * repeated. `approveAlways` rejects as well: the call it was given for keeps
 * waiting, and its card says why.
 */
export function useApprovalSettings(
  sessionId: string,
  enabled = true,
): UseApprovalSettingsResult {
  const watch = useCallback(
    (viewer: () => void) =>
      enabled ? watchApprovalState(sessionId, viewer) : () => {},
    [sessionId, enabled],
  )
  const read = () => approvalStateOf(sessionId)
  const { settings, status, lockedReason } = useSyncExternalStore(
    watch,
    read,
    read,
  )

  // Whoever waits when the gate goes away sends as on an engine without one.
  const waiting = useRef(new Set<() => void>())
  useEffect(() => {
    if (enabled) return
    for (const go of waiting.current) go()
    waiting.current.clear()
  }, [enabled])
  // A send that began before the gate was known may ask only after.
  const enabledNow = useRef(enabled)
  enabledNow.current = enabled
  const settled = useCallback((): Promise<void> | null => {
    const held = enabledNow.current ? approvalModeSettled(sessionId) : null
    if (!held) return null
    return new Promise((resolve, reject) => {
      waiting.current.add(resolve)
      held.then(resolve, reject).finally(() => waiting.current.delete(resolve))
    })
  }, [sessionId])

  const [modeNotice, setModeNotice] = useState<ModeNotice | null>(null)
  const dismissModeNotice = useCallback(() => setModeNotice(null), [])
  /** Counts the picks: only the last one's outcome shows. */
  const picksRef = useRef(0)
  /** The gate has said since that another mode holds than the one asked for. */
  const heardRef = useRef(false)
  // biome-ignore lint/correctness/useExhaustiveDependencies: each session has its own
  useEffect(() => {
    picksRef.current += 1
    setModeNotice(null)
  }, [sessionId])

  const asked = modeNotice?.kind === 'unanswered' ? modeNotice.asked : null
  const held = enabled && status === 'known' ? settings.mode : null
  useEffect(() => {
    if (!asked || !held) return
    if (held !== asked) heardRef.current = true
    else setModeNotice(heardRef.current ? { kind: 'late', mode: held } : null)
  }, [asked, held])

  useEffect(() => {
    if (enabled)
      return onApprovalSettingsChanged(sessionId, () => {
        const pick = picksRef.current
        void rereadApprovalMode(sessionId).then((mode) => {
          if (!mode || picksRef.current !== pick) return
          setModeNotice((n) => (n?.kind === 'refused' ? n : { kind: 'late', mode }))
        })
      })
    // A change it had not confirmed is lost with the gate.
    setModeNotice((n) => (n?.kind === 'unanswered' ? null : n))
  }, [sessionId, enabled])

  const unknown = enabled && (status === 'unread' || status === 'none')
  useEffect(() => {
    if (!unknown) return
    let stopped = false
    let timer: ReturnType<typeof setTimeout> | undefined
    const next = (tries: number) => {
      timer = setTimeout(() => {
        void rereadApprovalMode(sessionId).then(() => {
          if (!stopped) next(tries + 1)
        })
      }, retryAfter(tries))
    }
    next(0)
    return () => {
      stopped = true
      clearTimeout(timer)
    }
  }, [sessionId, unknown])

  const changes = useMemo(
    () => ({
      setMode: async (mode: PermissionMode) => {
        const pick = ++picksRef.current
        heardRef.current = false
        setModeNotice(null)
        try {
          await pickApprovalMode(sessionId, mode)
        } catch (err) {
          if (picksRef.current !== pick) return
          setModeNotice(
            isUnanswered(err)
              ? { kind: 'unanswered', asked: mode }
              : { kind: 'refused', reason: errText(err) },
          )
        }
      },
      addAlwaysAllow: (functionId: string) =>
        changeAllowlist(
          sessionId,
          (s) =>
            s.always_allow.some((e) => e.function_id === functionId)
              ? s
              : {
                  ...s,
                  always_allow: [...s.always_allow, byPerson(functionId)],
                },
          () => rpcAddAlwaysAllow(sessionId, functionId),
        ).catch(() => {}),
      removeAlwaysAllow: (functionId: string) =>
        changeAllowlist(
          sessionId,
          (s) => ({
            ...s,
            always_allow: s.always_allow.filter(
              (e) => e.function_id !== functionId,
            ),
          }),
          () => rpcRemoveAlwaysAllow(sessionId, functionId),
        ).catch(() => {}),
      approveAlways: (functionId: string, namespace?: string) =>
        changeAllowlist(
          sessionId,
          (s) =>
            s.approved_always.some(
              (e) =>
                (e.namespace ?? null) === (namespace ?? null) &&
                e.function_id === functionId,
            )
              ? s
              : {
                  ...s,
                  approved_always: [
                    ...s.approved_always,
                    byPerson(functionId, namespace),
                  ],
                },
          () => rpcApproveAlways(sessionId, functionId, namespace),
        ),
    }),
    [sessionId],
  )

  const known = enabled && status === 'known'
  return {
    settings,
    mode: known ? settings.mode : undefined,
    loading: enabled && status === 'reading',
    settled,
    lockedReason: enabled ? lockedReason : null,
    modeNotice,
    dismissModeNotice,
    ...changes,
  }
}
