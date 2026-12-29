/**
 * The harness's chat settings (`harness::chat-settings::*`, chat-projects
 * §1.2.5) for the whole tab: read once when the engine has them, kept current
 * by `harness::chat-settings::on-changed`, written as a server-side merge.
 * Phase 1 reads `descriptions.agent_writes` (Session descriptions); phase 3
 * the global `autocompact` (Settings › Chat › Auto-compact, §3.3.1);
 * claude-code-skip-permissions §1 `claude_code.skip_permissions` (Settings ›
 * Chat › Skip permission prompts); `tools`, the skills and MCP servers that
 * are off in every project (Settings › Chat › Skills and servers).
 */
import { useEffect, useMemo, useSyncExternalStore } from 'react'
import {
  type GlobalAutocompact,
  parseGlobalAutocompact,
} from '@/lib/autocompact'
import {
  CHAT_SETTINGS_CHANGED_FUNCTION_ID,
  type ChatSettings,
  getChatSettings,
  parseChatSettings,
  setChatSettings,
} from '@/lib/backend/projects'
import {
  type BackgroundSummary,
  parseBackgroundSummary,
} from '@/lib/background-summary'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import { type GlobalWorktrees, parseGlobalWorktrees } from '@/lib/chat-worktree'
import {
  type ClaudeAutoCompact,
  parseClaudeAutoCompact,
} from '@/lib/claude-auto-compact'
import { onEngineReturned } from '@/lib/engine-return'
import { type IdleCompaction, parseIdleCompaction } from '@/lib/idle-compaction'
import { getIiiClient } from '@/lib/iii-client'
import { parseCarryOnSetting } from '@/lib/limit-waits'
import { type NewChats, parseNewChats } from '@/lib/new-chats'
import {
  type PhoneNotices,
  parsePhoneNotices,
  rawNotices,
} from '@/lib/notices/phone'
import type { RepositorySettings } from '@/lib/repository-settings'
import {
  type ClaudeCodeSettings,
  parseClaudeCodeSettings,
  skipPermissionsPatch,
} from '@/lib/skip-permissions'
import {
  parseToolSwitches,
  type ToolSwitches,
  type ToolsPatch,
} from '@/lib/tool-switches'

interface State {
  newChatsStored: number
  settings: ChatSettings | null
  /** They were never read, and the last try failed. */
  failed: boolean
}

const WATCH_FN = 'ade::chat-settings-watch'
let state: State = { settings: null, failed: false, newChatsStored: 0 }
let active = false
let off: (() => void)[] = []
const listeners = new Set<() => void>()

/** Counts every change, so that a read knows when it is overtaken. */
let revision = 0

function set(settings: ChatSettings | null, failed = false): void {
  revision++
  state = { settings, failed, newChatsStored }
  for (const listener of listeners) listener()
}

/** Counts the changes the harness told of. */
let heard = 0

async function read(): Promise<void> {
  const before = revision
  try {
    const settings = await getChatSettings()
    if (before === revision) set(settings)
    // A change that was taken back counts too: what holds now is asked again.
    else if (active) await read()
  } catch {
    // Keep the last answer; without one, say so.
    if (active && !state.settings) set(null, true)
  }
}

function retry(): void {
  if (!state.settings) set(null)
  void read()
}

function start(): void {
  if (active) return
  active = true
  void read()
  void (async () => {
    try {
      const client = await getIiiClient()
      if (!active) return
      const localFnId = `${WATCH_FN}::${Math.random().toString(36).slice(2, 10)}`
      off.push(onEngineReturned(() => void read()))
      off.push(
        client.on(localFnId, (payload: unknown) => {
          const settings = (payload as { settings?: unknown } | null)?.settings
          heard++
          if (settings) set(parseChatSettings(settings))
          else void read()
        }),
      )
      off.push(
        client.observe(
          CHAT_SETTINGS_CHANGED_FUNCTION_ID,
          `${localFnId}::${client.browserId}`,
        ),
      )
    } catch {
      // read once is still right until the next start
    }
  })()
}

function stop(): void {
  if (!active) return
  active = false
  for (const dispose of off) dispose()
  off = []
  set(null)
}

/* ── claude_code.* (claude-code-skip-permissions §1) ── */

function claudeCodeGroup(
  settings: ChatSettings | null,
): Record<string, unknown> {
  const group = settings?.claude_code
  return group && typeof group === 'object' && !Array.isArray(group)
    ? (group as Record<string, unknown>)
    : {}
}

/** The settings with one `claude_code` key set, the rest as they are. */
function withClaudeCode(
  settings: ChatSettings,
  key: string,
  value: unknown,
): ChatSettings {
  return {
    ...settings,
    claude_code: { ...claudeCodeGroup(settings), [key]: value },
  }
}

/** The latest change of each key; an earlier one that ends after it is ignored. */
const claudeCodeRequests = new Map<string, number>()
/** The latest change of any key. */
let claudeCodeRequest = 0

/**
 * Write one key of `claude_code`: shown at once, then the harness's merged
 * answer. Only the key's latest change writes its answer or rolls back. A
 * rollback touches that key alone, so a change another device made to another
 * setting meanwhile stays, and the harness is read again to settle what an
 * overlapping earlier change may have left.
 */
async function setClaudeCode(
  key: string,
  value: unknown,
  patch: Record<string, unknown>,
): Promise<void> {
  const seq = (claudeCodeRequests.get(key) ?? 0) + 1
  claudeCodeRequests.set(key, seq)
  const overall = ++claudeCodeRequest
  const latest = () => claudeCodeRequests.get(key) === seq
  const was = claudeCodeGroup(state.settings)[key]
  if (state.settings) set(withClaudeCode(state.settings, key, value))
  try {
    const answer = await setChatSettings(patch)
    if (overall === claudeCodeRequest) set(answer)
    // Another key's change went out since: this answer may not have it.
    else if (latest() && state.settings) {
      set(withClaudeCode(state.settings, key, claudeCodeGroup(answer)[key]))
    }
  } catch (err) {
    if (latest()) {
      if (state.settings && was !== undefined) {
        set(withClaudeCode(state.settings, key, was))
      }
      const before = revision
      void getChatSettings().then(
        (settings) => {
          if (!latest()) return
          if (before === revision) set(settings)
          else void read()
        },
        () => {
          // keep the rolled-back value
        },
      )
    }
    throw err
  }
}

async function setTools(patch: ToolsPatch): Promise<void> {
  set(await setChatSettings({ tools: patch }))
}
/** The settings with `change` in the `compaction` group, the rest as it is. */
function withCompaction(
  settings: ChatSettings,
  change: Record<string, unknown>,
): ChatSettings {
  return {
    ...settings,
    compaction: { ...compactionGroup(settings), ...change },
  }
}

function compactionGroup(
  settings: ChatSettings | null,
): Record<string, unknown> {
  const group = settings?.compaction
  return group && typeof group === 'object' && !Array.isArray(group)
    ? (group as Record<string, unknown>)
    : {}
}

/** The latest `compaction` change; an earlier one that ends after it is ignored. */
let compactionRequest = 0
/** Changes on their way, and the group as the harness last had it. */
let compactionPending = 0
let compactionHeld: Record<string, unknown> = {}

/**
 * Write one key of `compaction`, as [`setSkipPermissions`] writes its own. A
 * refusal goes back to what the harness has, never to a change that was
 * itself on its way.
 */
async function setCompaction(key: string, value: unknown): Promise<void> {
  const seq = ++compactionRequest
  const before = heard
  if (compactionPending++ === 0) {
    compactionHeld = compactionGroup(state.settings)
  }
  // What cannot be read leaves what is shown.
  const settle = () =>
    getChatSettings().then(
      (settings) => {
        if (seq === compactionRequest) set(settings)
      },
      () => {},
    )
  if (state.settings) set(withCompaction(state.settings, { [key]: value }))
  try {
    const answer = await setChatSettings({ compaction: { [key]: value } })
    compactionHeld = compactionGroup(answer)
    if (seq !== compactionRequest) return
    // This answer or what was told meanwhile: only the harness knows which is newer.
    if (heard === before) set(answer)
    else await settle()
  } catch (err) {
    if (seq === compactionRequest) {
      if (state.settings) {
        set({ ...state.settings, compaction: compactionHeld })
      }
      void settle()
    }
    throw err
  } finally {
    compactionPending--
  }
}

const setIdleCompaction = (idle: IdleCompaction): Promise<void> =>
  setCompaction('idle', idle)

const setBackgroundSummary = (on: boolean): Promise<void> =>
  setCompaction('background', on)

/* ── new_chats: what a new chat starts on ── */

let newChatsRequest = 0
/** Counts the changes the harness has stored. */
let newChatsStored = 0

/**
 * Shown at once, then the harness's merged answer. Only the latest change
 * writes its answer; a refused one reads the harness again.
 */
async function setNewChats(patch: Partial<NewChats>): Promise<void> {
  const seq = ++newChatsRequest
  const was = parseNewChats(state.settings)
  if (state.settings && was)
    set({ ...state.settings, new_chats: { ...was, ...patch } })
  try {
    const answer = await setChatSettings({ new_chats: patch })
    newChatsStored += 1
    if (seq === newChatsRequest) set(answer)
  } catch (err) {
    if (seq === newChatsRequest) {
      if (state.settings && was) set({ ...state.settings, new_chats: was })
      void getChatSettings().then(
        (settings) => {
          if (seq === newChatsRequest) set(settings)
        },
        () => {
          // keep the rolled-back value
        },
      )
    }
    throw err
  }
}

/* ── notices (`lib/notices/phone.ts`) ── */

/** Shown at once; the harness's answer or, refused, what it still has wins. */
async function setNotices(patch: Partial<PhoneNotices>): Promise<void> {
  const before = state.settings
  if (before) set({ ...before, notices: { ...rawNotices(before), ...patch } })
  try {
    set(await setChatSettings({ notices: patch }))
  } catch (err) {
    if (before) set(before)
    void read()
    throw err
  }
}
const setSkipPermissions = (on: boolean): Promise<void> =>
  setClaudeCode('skip_permissions', on, skipPermissionsPatch(on))

const setClaudeAutoCompact = (value: ClaudeAutoCompact): Promise<void> =>
  setClaudeCode('auto_compact', value, { claude_code: { auto_compact: value } })

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

const getState = () => state

export interface ChatSettingsApi {
  /** The engine has `harness::chat-settings::*`. */
  available: boolean
  settings: ChatSettings | null
  /**
   * The settings have been read: until then `autocompact` is a placeholder
   * (off), never shown as what applies.
   */
  loaded: boolean
  /** The settings were never read, and the last try failed: `retry` reads again. */
  failed: boolean
  retry: () => void
  /**
   * Agents are told which device a message was written on (`tell_device`);
   * null until the settings are read, and on a harness without it.
   */
  tellDevice: boolean | null
  setTellDevice: (on: boolean) => Promise<void>
  /** Agents write descriptions (`descriptions.agent_writes`, default true). */
  agentWrites: boolean
  setAgentWrites: (on: boolean) => Promise<void>
  /**
   * The global auto-compact (phase 3); off until the settings are read, and
   * on an engine without it.
   */
  autocompact: GlobalAutocompact
  /**
   * Write the whole global auto-compact. A typed rejection (`bad_tokens`,
   * `bad_instructions`, `bad_setting`, D167) is thrown back with the
   * shown value restored.
   */
  setAutocompact: (next: GlobalAutocompact) => Promise<void>
  /** What new chats start on; null until read, and on a harness without it. */
  newChats: NewChats | null
  /**
   * Another number once the harness has stored a change: `newChats` shows it
   * before, when the harness still answers by the old one.
   */
  newChatsStored: number
  /** A rejection is thrown back with what was there restored. */
  setNewChats: (patch: Partial<NewChats>) => Promise<void>
  /**
   * Claude Code's settings (claude-code-skip-permissions §1): null until the
   * settings are read, and on a harness without them (D8: every control of
   * that project hides).
   */
  claudeCode: ClaudeCodeSettings | null
  /**
   * Turn "Skip permission prompts" on or off
   * (`{claude_code: {skip_permissions}}`). A rejection is thrown back with
   * that key restored (the latest change only).
   */
  setSkipPermissions: (on: boolean) => Promise<void>
  /** What is off in every project whose own switches don't say otherwise. */
  tools: ToolSwitches
  /** Switch the names in `patch`; the shown value changes once it is saved. */
  setTools: (patch: ToolsPatch) => Promise<void>
  /**
   * What happens with a long chat its provider no longer has cached: null
   * until the settings are read, and on a harness without it.
   */
  idleCompaction: IdleCompaction | null
  /** A rejection is thrown back with the shown value restored. */
  setIdleCompaction: (idle: IdleCompaction) => Promise<void>
  /**
   * The summary written in the background: null until the settings are read,
   * and on a harness without it.
   */
  backgroundSummary: BackgroundSummary | null
  /** Turn it on or off. A rejection is thrown back with it restored. */
  setBackgroundSummary: (on: boolean) => Promise<void>
  /** New chats in git worktrees; null until read, and on a harness without it. */
  worktrees: GlobalWorktrees | null
  /** Change it; a rejection is thrown back with the shown value restored. */
  setWorktrees: (patch: Partial<GlobalWorktrees>) => Promise<void>
  /**
   * Chats carry on by themselves after a usage limit (`limits.carry_on`): null
   * until the settings are read, and on a harness without it.
   */
  carryOn: boolean | null
  setCarryOn: (on: boolean) => Promise<void>
  /** Changes the fields named of `repositories`, for every project. */
  setRepositories: (patch: Partial<RepositorySettings>) => Promise<void>
  /** Notices on the phone; null where nobody offers a way to one. */
  phoneNotices: PhoneNotices | null
  /** A rejection is thrown back with the shown value restored. */
  setPhoneNotices: (patch: Partial<PhoneNotices>) => Promise<void>
  /** Where Claude Code compacts its chats: null as [`claudeCode`] is. */
  claudeAutoCompact: ClaudeAutoCompact | null
  /** A rejection is thrown back with the shown value restored. */
  setClaudeAutoCompact: (value: ClaudeAutoCompact) => Promise<void>
}

export function useChatSettings(enabled = true): ChatSettingsApi {
  const caps = useChatCapabilities(enabled)
  const available = caps.chatSettings
  useEffect(() => {
    if (!enabled) return
    if (available) start()
    else if (caps.loaded) stop()
  }, [enabled, available, caps.loaded])
  const current = useSyncExternalStore(subscribe, getState, getState)
  return useMemo(
    () => ({
      available,
      settings: current.settings,
      loaded: current.settings !== null,
      failed: current.failed,
      retry,
      tellDevice:
        typeof current.settings?.tell_device === 'boolean'
          ? current.settings.tell_device
          : null,
      setTellDevice: async (on: boolean) => {
        const before = current.settings
        if (before) set({ ...before, tell_device: on })
        try {
          set(await setChatSettings({ tell_device: on }))
        } catch (err) {
          set(before)
          throw err
        }
      },
      agentWrites: current.settings?.descriptions.agent_writes ?? true,
      setAgentWrites: async (on: boolean) => {
        const before = current.settings
        if (before) {
          set({
            ...before,
            descriptions: { ...before.descriptions, agent_writes: on },
          })
        }
        try {
          set(await setChatSettings({ descriptions: { agent_writes: on } }))
        } catch (err) {
          set(before)
          throw err
        }
      },
      autocompact: parseGlobalAutocompact(current.settings?.autocompact),
      setAutocompact: async (next: GlobalAutocompact) => {
        const before = current.settings
        if (before) set({ ...before, autocompact: next })
        try {
          set(await setChatSettings({ autocompact: next }))
        } catch (err) {
          set(before)
          throw err
        }
      },
      newChats: parseNewChats(current.settings),
      newChatsStored: current.newChatsStored,
      setNewChats,
      claudeCode: parseClaudeCodeSettings(current.settings),
      setSkipPermissions,
      tools: parseToolSwitches(current.settings?.tools),
      setTools,
      idleCompaction: parseIdleCompaction(current.settings),
      setIdleCompaction,
      backgroundSummary: parseBackgroundSummary(current.settings),
      setBackgroundSummary,
      worktrees: parseGlobalWorktrees(current.settings),
      setWorktrees: async (patch: Partial<GlobalWorktrees>) => {
        const before = current.settings
        const change = {
          ...(patch.newChats === undefined
            ? {}
            : { new_chats: patch.newChats }),
          ...(patch.fromRemote === undefined
            ? {}
            : { from_remote: patch.fromRemote }),
        }
        if (before) {
          const shown = before.worktrees as Record<string, unknown> | undefined
          set({ ...before, worktrees: { ...shown, ...change } })
        }
        try {
          set(await setChatSettings({ worktrees: change }))
        } catch (err) {
          // Only this setting: another one may have changed meanwhile.
          if (state.settings)
            set({ ...state.settings, worktrees: before?.worktrees })
          throw err
        }
      },
      carryOn: parseCarryOnSetting(current.settings),
      setCarryOn: async (on: boolean) => {
        const before = current.settings
        if (before) {
          const limits = { ...(before.limits as object), carry_on: on }
          set({ ...before, limits })
        }
        try {
          set(await setChatSettings({ limits: { carry_on: on } }))
        } catch (err) {
          set(before)
          throw err
        }
      },
      setRepositories: async (repositories) =>
        set(await setChatSettings({ repositories })),
      phoneNotices: parsePhoneNotices(current.settings),
      setPhoneNotices: setNotices,
      claudeAutoCompact: parseClaudeAutoCompact(current.settings),
      setClaudeAutoCompact,
    }),
    [available, current],
  )
}

/** Tests and stories. */
export function seedChatSettingsForTests(settings: ChatSettings | null): void {
  set(settings)
}

/**
 * Tests: stop observing and forget everything, so the next view that asks
 * starts the store (and its `on-changed` subscription) afresh.
 */
export function resetChatSettingsForTests(): void {
  stop()
  claudeCodeRequests.clear()
  compactionRequest = 0
  compactionPending = 0
  newChatsRequest = 0
  newChatsStored = 0
  set(null)
}
