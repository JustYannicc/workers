import { GENERAL_ANCHOR as A } from './general-settings-index'
import type { SettingsSearchField } from './settings-search'

/**
 * The pages of Settings and their order in the sidebar, by topic rather than
 * by the worker that happens to own a value. After T3 Code's settings
 * (MIT, Copyright (c) 2026 T3 Tools Inc.).
 */
export type SettingsPageId =
  | 'general'
  | 'appearance'
  | 'chat'
  | 'harnesses'
  | 'permissions'
  | 'projects'
  | 'workers'

export const SETTINGS_PAGE_LABELS: Record<SettingsPageId, string> = {
  general: 'General',
  appearance: 'Appearance',
  chat: 'Chat',
  harnesses: 'Harnesses',
  permissions: 'Permissions',
  projects: 'Projects',
  workers: 'Workers',
}

/** A page of the ADE's own, or the settings form of a worker family. */
export type SettingsNavTarget =
  | { kind: 'page'; page: SettingsPageId }
  | { kind: 'worker'; family: string; label: string }

export interface SettingsNavGroupSpec {
  heading: string
  /** Set apart by space alone; the heading is still read out. */
  headingHidden?: true
  targets: readonly SettingsNavTarget[]
}

const page = (id: SettingsPageId): SettingsNavTarget => ({
  kind: 'page',
  page: id,
})
const worker = (family: string, label: string): SettingsNavTarget => ({
  kind: 'worker',
  family,
  label,
})

/**
 * A worker people know by its topic gets its own entry; every other worker
 * is on Workers. A worker that isn't registered has no entry.
 */
export const SETTINGS_NAV_GROUPS: readonly SettingsNavGroupSpec[] = [
  {
    heading: 'Preferences',
    headingHidden: true,
    targets: [
      page('general'),
      page('appearance'),
      page('chat'),
      worker('voice', 'Voice'),
    ],
  },
  {
    heading: 'Agents',
    targets: [
      page('harnesses'),
      worker('llm-router', 'Providers'),
      page('permissions'),
      worker('iii-directory', 'Skills'),
      worker('memory', 'Memory'),
      worker('browser', 'Browser'),
    ],
  },
  {
    heading: 'Code',
    targets: [
      page('projects'),
      worker('ide', 'Files & editor'),
      worker('github', 'Source control'),
    ],
  },
  {
    heading: 'More',
    headingHidden: true,
    targets: [page('workers')],
  },
]

/** The page a row or section of the ADE's own settings is on, by its anchor. */
const ANCHOR_PAGES: Partial<Record<string, SettingsPageId>> = {
  [A.appearance]: 'appearance',
  [A.theme]: 'appearance',
  [A.date]: 'appearance',
  [A.clock]: 'appearance',
  [A.chat]: 'chat',
  [A.sendKey]: 'chat',
  [A.autocompact]: 'chat',
  [A.sessionDescriptions]: 'chat',
  [A.harnesses]: 'harnesses',
  [A.harnessDefault]: 'harnesses',
  [A.claudeAccounts]: 'harnesses',
  [A.skipPermissions]: 'harnesses',
  [A.projects]: 'projects',
  [A.permissions]: 'permissions',
  [A.defaultMode]: 'permissions',
  [A.allowlist]: 'permissions',
  [A.filesystem]: 'permissions',
  [A.permanentRoots]: 'permissions',
}

/** The page of the first anchor that has one; a row nobody placed is on General. */
export function settingsPageOfAnchors(
  anchors: readonly string[],
): SettingsPageId {
  for (const anchor of anchors) {
    const page = ANCHOR_PAGES[anchor]
    if (page) return page
  }
  return 'general'
}

/** A row named after its section only: the section's page. */
const SECTION_PAGES: Partial<Record<string, SettingsPageId>> = {
  Appearance: 'appearance',
  Chat: 'chat',
  Harnesses: 'harnesses',
  Permissions: 'permissions',
  'Filesystem access': 'permissions',
}

/** The page a search hit opens: by its anchor, else by its section. */
export function settingsPageOfField(
  field: Pick<SettingsSearchField, 'anchor' | 'label' | 'trail'>,
): SettingsPageId {
  return (
    (field.anchor && ANCHOR_PAGES[field.anchor]) ||
    SECTION_PAGES[field.trail[0] ?? field.label] ||
    'general'
  )
}

const PAGE_IDS = Object.keys(SETTINGS_PAGE_LABELS) as SettingsPageId[]

/** `#/configuration/workers` is taken: it opens the menu on a phone. */
const WORKERS_SEGMENT = 'all-workers'

export function hashForSettingsPage(id: SettingsPageId): string {
  if (id === 'general') return '#/configuration'
  return `#/configuration/${id === 'workers' ? WORKERS_SEGMENT : id}`
}

/** An unknown or missing page is General, as an old link expects. */
export function settingsPageFromHash(hash: string): SettingsPageId {
  return PAGE_IDS.find((id) => hashForSettingsPage(id) === hash) ?? 'general'
}
