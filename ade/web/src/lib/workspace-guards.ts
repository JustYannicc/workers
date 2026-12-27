/**
 * Unsaved-work registry, one mark per pane; closing the pane or its tab asks
 * first. A chat's own panel (`lib/chat-panels.ts`) can be on screen in several
 * workspace tabs, and stays with its chat when one of them closes: its mark is
 * the same in all of them, and no tab's.
 */

import { useEffect, useSyncExternalStore } from 'react'

export interface DirtyEntry {
  /** The tab the pane was in when it reported last. */
  tabId: string
  paneId: string
  reason: string
}

const entries = new Map<string, DirtyEntry>()
const listeners = new Set<() => void>()
let snapshot: DirtyEntry[] = []

function emit(): void {
  snapshot = [...entries.values()]
  for (const listener of listeners) listener()
}

/** Mark a pane dirty (`reason` names the work) or clean (`false`). */
export function setPaneDirty(
  tabId: string,
  paneId: string,
  reason: string | false,
): void {
  withdrawn.delete(paneId)
  if (reason === false) {
    if (!entries.delete(paneId)) return
  } else {
    const current = entries.get(paneId)
    if (current?.reason === reason && current.tabId === tabId) return
    entries.set(paneId, { tabId, paneId, reason })
  }
  emit()
}

const outOfSight = new Set<string>()
/** Taken back by a page out of sight, which still has the work in it. */
const withdrawn = new Set<string>()

/** The tabs mounted behind the one on screen. */
export function setTabsOutOfSight(tabIds: readonly string[]): void {
  outOfSight.clear()
  for (const id of tabIds) outOfSight.add(id)
}

/**
 * What a page says about its own work. Not heard while its tab is out of
 * sight: a page takes its reason back when its effects are cleaned up, and
 * there that means hidden, with the unsaved work still in it.
 */
export function reportPaneDirty(
  tabId: string,
  paneId: string,
  reason: string | false,
): void {
  const entry = entries.get(paneId)
  if (outOfSight.has(tabId)) {
    if (reason === false && entry) withdrawn.add(paneId)
    return
  }
  // A chat's own panel can also wait in another tab, with unsaved work of its
  // own. This one has none, which says nothing about that.
  const otherHasIt =
    entry && entry.tabId !== tabId && outOfSight.has(entry.tabId)
  if (reason === false && otherHasIt) return
  setPaneDirty(tabId, paneId, reason)
}

/** What a tab's pages took back out of sight is gone: they came back without it, or were unmounted. */
export function dropWithdrawnDirty(tabId: string): void {
  for (const k of [...withdrawn]) {
    const entry = entries.get(k)
    if (!entry) withdrawn.delete(k)
    else if (entry.tabId === tabId) setPaneDirty(tabId, entry.paneId, false)
  }
}

type PaneIds = ReadonlySet<string>
const NONE: PaneIds = new Set()

/** Drop every reason a tab's panes registered (the tab is gone), but not
    those of the chats' own panels. */
export function clearTabDirty(tabId: string, chatPanes: PaneIds = NONE): void {
  let changed = false
  for (const [k, entry] of entries) {
    if (entry.tabId === tabId && !chatPanes.has(entry.paneId)) {
      entries.delete(k)
      changed = true
    }
  }
  if (changed) emit()
}

/** Drop entries whose tab or pane no longer exists in the layout. A chat's own
    panel holds its unsaved work while another chat is on screen. */
export function pruneDirty(
  tabIds: Set<string>,
  paneIdsByTab: Map<string, Set<string>>,
  chatPanes: PaneIds = NONE,
): void {
  let changed = false
  for (const [k, entry] of entries) {
    if (chatPanes.has(entry.paneId)) continue
    const panes = paneIdsByTab.get(entry.tabId)
    if (!tabIds.has(entry.tabId) || (panes && !panes.has(entry.paneId))) {
      entries.delete(k)
      changed = true
    }
  }
  if (changed) emit()
}

/** What closing the tab would lose. */
export function dirtyReasonsForTab(
  tabId: string,
  chatPanes: PaneIds = NONE,
): string[] {
  return snapshot
    .filter((e) => e.tabId === tabId && !chatPanes.has(e.paneId))
    .map((e) => e.reason)
}

export function dirtyReasonsForPane(paneId: string): string[] {
  return snapshot.filter((e) => e.paneId === paneId).map((e) => e.reason)
}

export function anyDirty(): boolean {
  return snapshot.length > 0
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

export function useDirtyEntries(): DirtyEntry[] {
  return useSyncExternalStore(
    subscribe,
    () => snapshot,
    () => snapshot,
  )
}

/** Guard a pane for as long as `reason` is set; cleared on unmount. */
export function usePaneDirty(
  tabId: string,
  paneId: string,
  reason: string | false,
): void {
  useEffect(() => {
    setPaneDirty(tabId, paneId, reason)
    return () => setPaneDirty(tabId, paneId, false)
  }, [tabId, paneId, reason])
}

/** Test seam. */
export function resetDirtyRegistry(): void {
  entries.clear()
  outOfSight.clear()
  withdrawn.clear()
  emit()
}
