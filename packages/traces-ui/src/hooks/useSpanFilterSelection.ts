// Server-persisted span-filter selection for the trace detail views.
//
// The hidden span groups / workers picked in the funnel menu live in the
// host's settings (`TracesSettingsStore`) under `traces.spanFilters` (model
// in `lib/spanFilters.ts`). ONE instance of this hook sits at the page
// level and is handed to both the timeline and the waterfall, so the
// selection is shared across the detail tabs, survives reloads, and — when
// the store is server-side — follows it across browser tabs.
//
// On top of the user's own picks, functions registered with
// `trace_hidden: true` metadata (session/context bookkeeping,
// `harness::turn` — see workers/docs/sops/trace-hidden-functions.md) are
// hidden BY DEFAULT: their group keys merge into `hiddenGroups` unless the
// user unhid them, and that unhide persists as `shownGroups`.
//
// Toggles hit LOCAL state immediately; persistence is a debounced
// fire-and-forget read-modify-write of the whole settings value, so a slow
// or unavailable settings store never lags the menu — the selection
// then simply lives in memory for the session. Cross-tab concurrency is
// last-write-wins, same as saved views.

import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  EMPTY_HIDDEN_IDS,
  rememberedHiddenIds,
  sameHiddenIdSet,
} from '../api/hidden-functions'
import { useTraceSource } from '../host'
import {
  EMPTY_SPAN_FILTER_PREFS,
  effectiveSpanFilters,
  parseSpanFilters,
  type SpanFilterControls,
  type SpanFilterPrefs,
  withSpanFilters,
} from '../lib/spanFilters'
import { useStoredSettings } from './useStoredSettings'

const TRACE_HIDDEN_FUNCTIONS_QUERY_KEY = ['traceHiddenFunctions']

const SAVE_DEBOUNCE_MS = 400

const samePrefs = (a: SpanFilterPrefs, b: SpanFilterPrefs) =>
  sameHiddenIdSet(a.hiddenGroups, b.hiddenGroups) &&
  sameHiddenIdSet(a.hiddenWorkers, b.hiddenWorkers) &&
  sameHiddenIdSet(a.shownGroups, b.shownGroups) &&
  sameHiddenIdSet(a.shownInternal, b.shownInternal)

export function useSpanFilterSelection(): SpanFilterControls {
  const { settings, data } = useStoredSettings()
  const source = useTraceSource()

  // Producer-default-hidden groups (`trace_hidden: true` registration
  // metadata). Registrations only change on worker deploys, so a long
  // staleTime is fine; failures resolve to the ids of last time, which also
  // stand in until the first answer. An answer with the same ids (the first
  // one too) keeps the same Set instance: the selection below — and the trace
  // list's verdict cache, keyed on the selection's identity — hangs off it, and a fresh-but-equal Set used to
  // reset that cache mid-session, blinking rows out and back in (MOT-4621).
  const { data: answered } = useQuery<ReadonlySet<string>>({
    queryKey: TRACE_HIDDEN_FUNCTIONS_QUERY_KEY,
    queryFn: () => source.hiddenFunctionIds?.() ?? EMPTY_HIDDEN_IDS,
    placeholderData: rememberedHiddenIds,
    staleTime: 5 * 60_000,
    retry: 1,
  })
  const producerHiddenRef = useRef<ReadonlySet<string>>(EMPTY_HIDDEN_IDS)
  if (!sameHiddenIdSet(producerHiddenRef.current, answered ?? EMPTY_HIDDEN_IDS))
    producerHiddenRef.current = answered ?? EMPTY_HIDDEN_IDS
  const producerHidden = producerHiddenRef.current

  const [prefs, setPrefs] = useState<SpanFilterPrefs>(EMPTY_SPAN_FILTER_PREFS)

  // Hydrate once from the server value; after that, local toggles win
  // over refetches (last-write-wins is fine for a single-operator tool).
  const hydrated = useRef(false)
  const client = useQueryClient()
  useEffect(() => {
    if (hydrated.current || data == null || !settings) return
    hydrated.current = true
    // `data` is as old as the last render, which a page out of sight skips.
    const stored = client.getQueryData<typeof data>(settings.queryKey) ?? data
    const next = parseSpanFilters(stored)
    // The rows' verdicts hang off the selection's identity (above).
    setPrefs((prev) => (samePrefs(prev, next) ? prev : next))
  }, [data, client, settings])

  // Out of sight another pane may change them: they are read again on return,
  // but never from before a save of our own that is still on its way.
  const away = useRef(false)
  const saves = useRef(0)
  const persist = useCallback(
    async (next: SpanFilterPrefs) => {
      // Configuration worker unavailable — keep the selection in-memory.
      if (data == null || !settings) return
      saves.current += 1
      try {
        settings.update((value) => withSpanFilters(value, next), data)
        await settings.settled()
      } catch {
        // Best-effort persistence; the in-memory selection stays live.
      } finally {
        saves.current -= 1
        if (away.current && saves.current === 0) hydrated.current = false
      }
    },
    [data, settings],
  )

  // Debounced save: a burst of toggles collapses into one write. `dirty`
  // keeps the mount + hydration passes from writing back what was read.
  const dirty = useRef(false)
  useEffect(() => {
    if (!dirty.current) return
    const timer = setTimeout(() => {
      dirty.current = false
      void persist(prefs)
    }, SAVE_DEBOUNCE_MS)
    return () => clearTimeout(timer)
  }, [prefs, persist])
  // A toggle made just before the page is left is saved then: on return it
  // could go over a newer one from another pane.
  const latest = useRef({ prefs, persist })
  latest.current = { prefs, persist }
  useEffect(() => {
    away.current = false
    return () => {
      away.current = true
      if (dirty.current) {
        dirty.current = false
        void latest.current.persist(latest.current.prefs)
      }
      if (saves.current === 0) hydrated.current = false
    }
  }, [])

  const toggleGroup = useCallback((key: string) => {
    dirty.current = true
    setPrefs((prev) => {
      const defaults = producerHiddenRef.current
      const hiddenGroups = new Set(prev.hiddenGroups)
      const shownGroups = new Set(prev.shownGroups)
      const effectivelyHidden =
        hiddenGroups.has(key) || (defaults.has(key) && !shownGroups.has(key))
      if (effectivelyHidden) {
        // Unhide: drop any direct hide; a producer default additionally
        // needs a persistent "shown" override.
        hiddenGroups.delete(key)
        if (defaults.has(key)) shownGroups.add(key)
      } else {
        hiddenGroups.add(key)
        shownGroups.delete(key)
      }
      return { ...prev, hiddenGroups, shownGroups }
    })
  }, [])

  const toggleWorker = useCallback((key: string) => {
    dirty.current = true
    setPrefs((prev) => {
      const hiddenWorkers = new Set(prev.hiddenWorkers)
      if (!hiddenWorkers.delete(key)) hiddenWorkers.add(key)
      return { ...prev, hiddenWorkers }
    })
  }, [])

  // Internal families (`iii.tag.hidden`) are hidden by DEFAULT; the pref
  // records the ones the user revealed.
  const toggleInternal = useCallback((family: string) => {
    dirty.current = true
    setPrefs((prev) => {
      const shownInternal = new Set(prev.shownInternal)
      if (!shownInternal.delete(family)) shownInternal.add(family)
      return { ...prev, shownInternal }
    })
  }, [])

  // "show all": also overrides every producer default and reveals the
  // internal families currently in view (passed by the menu — families
  // derive from spans, the hook cannot know them), so the trace really
  // does show everything until the user hides things again.
  const clear = useCallback((visibleInternal?: readonly string[]) => {
    dirty.current = true
    setPrefs((prev) => ({
      hiddenGroups: new Set(),
      hiddenWorkers: new Set(),
      shownGroups: new Set(producerHiddenRef.current),
      shownInternal: new Set([
        ...prev.shownInternal,
        ...(visibleInternal ?? []),
      ]),
    }))
  }, [])

  const selection = useMemo(
    () => effectiveSpanFilters(prefs, producerHidden),
    [prefs, producerHidden],
  )

  const defaults = useMemo(
    () => ({
      hiddenGroups: producerHidden,
      hiddenWorkers: EMPTY_HIDDEN_IDS,
      shownInternal: EMPTY_HIDDEN_IDS,
    }),
    [producerHidden],
  )

  // Stable identity so consumers can hang memos off the controls object —
  // it only changes when the selection itself does.
  return useMemo(
    () => ({
      ...selection,
      defaults,
      toggleGroup,
      toggleWorker,
      toggleInternal,
      clear,
    }),
    [selection, defaults, toggleGroup, toggleWorker, toggleInternal, clear],
  )
}
