/**
 * The harness's chat settings (`harness::chat-settings::*`, chat-projects
 * §1.2.5) for the whole tab: read once when the engine has them, kept current
 * by `harness::chat-settings::on-changed`, written as a server-side merge.
 * Phase 1 reads `descriptions.agent_writes` (Session descriptions); phase 3
 * the global `autocompact` (Settings › Chat › Auto-compact, §3.3.1);
 * claude-code-skip-permissions §1 `claude_code.skip_permissions` (Settings ›
 * Chat › Skip permission prompts).
 */
import { useEffect, useMemo, useSyncExternalStore } from 'react'
import { parseGoOnAfterRestart } from '@/lib/after-restart'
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
import { useChatCapabilities } from '@/lib/chat-capabilities'
import { type GlobalWorktrees, parseGlobalWorktrees } from '@/lib/chat-worktree'
import {
  type ClaudeAutoCompact,
  parseClaudeAutoCompact,
} from '@/lib/claude-auto-compact'
import { onEngineReturned } from '@/lib/engine-return'
import { getIiiClient } from '@/lib/iii-client'
import type { RepositorySettings } from '@/lib/repository-settings'
import { parseCarryOnSetting } from '@/lib/limit-waits'
import { type NewChats, parseNewChats } from '@/lib/new-chats'
import {
  type ClaudeCodeSettings,
  parseClaudeCodeSettings,
  skipPermissionsPatch,
} from '@/lib/skip-permissions'

interface State {
  settings: ChatSettings | null
}

const WATCH_FN = 'ade::chat-settings-watch'
let state: State = { settings: null }
let active = false
let off: (() => void)[] = []
const listeners = new Set<() => void>()

/** Counts every change, so that a read knows when it is overtaken. */
let revision = 0

function set(settings: ChatSettings | null): void {
  revision++
  state = { settings }
  for (const listener of listeners) listener()
}

async function read(): Promise<void> {
  const before = revision
  try {
    const settings = await getChatSettings()
    if (before === revision) set(settings)
    // A change that was taken back counts too: what holds now is asked again.
    else if (active) await read()
  } catch {
    // keep the last answer
  }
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

/* ── claude_code.* (claude-code-skip-permissions §1), limits.* ── */

/** The groups of settings written one key at a time. */
type Group = 'claude_code' | 'limits'

function groupOf(
  settings: ChatSettings | null,
  name: Group,
): Record<string, unknown> {
  const group = settings?.[name]
  return group && typeof group === 'object' && !Array.isArray(group)
    ? (group as Record<string, unknown>)
    : {}
}

/** The settings with one key of a group set, the rest as they are. */
function withKey(
  settings: ChatSettings,
  group: Group,
  key: string,
  value: unknown,
): ChatSettings {
  return {
    ...settings,
    [group]: { ...groupOf(settings, group), [key]: value },
  }
}

/** The latest change of each key; an earlier one that ends after it is ignored. */
const keyRequests = new Map<string, number>()
/** The latest change of any key. */
let keyRequest = 0

/**
 * Write one key of a group: shown at once, then the harness's merged
 * answer. Only the key's latest change writes its answer or rolls back. A
 * rollback touches that key alone, so a change another device made to another
 * setting meanwhile stays, and the harness is read again to settle what an
 * overlapping earlier change may have left.
 */
async function setKey(
  group: Group,
  key: string,
  value: unknown,
  patch: Record<string, unknown> = { [group]: { [key]: value } },
): Promise<void> {
  const id = `${group}.${key}`
  const seq = (keyRequests.get(id) ?? 0) + 1
  keyRequests.set(id, seq)
  const overall = ++keyRequest
  const latest = () => keyRequests.get(id) === seq
  const was = groupOf(state.settings, group)[key]
  if (state.settings) set(withKey(state.settings, group, key, value))
  try {
    const answer = await setChatSettings(patch)
    if (overall === keyRequest) set(answer)
    // Another key's change went out since: this answer may not have it.
    else if (latest() && state.settings) {
      set(withKey(state.settings, group, key, groupOf(answer, group)[key]))
    }
  } catch (err) {
    if (latest()) {
      if (state.settings && was !== undefined) {
        set(withKey(state.settings, group, key, was))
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

const setSkipPermissions = (on: boolean): Promise<void> =>
  setKey('claude_code', 'skip_permissions', on, skipPermissionsPatch(on))

const setClaudeAutoCompact = (value: ClaudeAutoCompact): Promise<void> =>
  setKey('claude_code', 'auto_compact', value)

const setCarryOn = (on: boolean): Promise<void> =>
  setKey('limits', 'carry_on', on)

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

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

const getState = () => state

function parseProjectsFolder(
  settings: ChatSettings | null,
): string | null | undefined {
  if (!settings || !('projects_folder' in settings)) return undefined
  const folder = settings.projects_folder
  return typeof folder === 'string' && folder ? folder : null
}

export interface ChatSettingsApi {
  /** The engine has `harness::chat-settings::*`. */
  available: boolean
  settings: ChatSettings | null
  /**
   * The settings have been read: until then `autocompact` is a placeholder
   * (off), never shown as what applies.
   */
  loaded: boolean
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
  /** Changes the fields named of `repositories`, for every project. */
  setRepositories: (patch: Partial<RepositorySettings>) => Promise<void>
  /**
   * Chats carry on by themselves after a usage limit (`limits.carry_on`): null
   * until the settings are read, and on a harness without it.
   */
  carryOn: boolean | null
  setCarryOn: (on: boolean) => Promise<void>
  /**
   * What was queued goes on by itself after a restart
   * (`queue.go_on_after_restart`): null until the settings are read, and on a
   * harness without it.
   */
  goOnAfterRestart: boolean | null
  setGoOnAfterRestart: (on: boolean) => Promise<void>
  /** New chats in git worktrees; null until read, and on a harness without it. */
  worktrees: GlobalWorktrees | null
  /** Change it; a rejection is thrown back with the shown value restored. */
  setWorktrees: (patch: Partial<GlobalWorktrees>) => Promise<void>
  /** Where clones and new projects go (`projects_folder`): null is the home
   *  folder; undefined until read, and on a harness without it. */
  projectsFolder: string | null | undefined
  setProjectsFolder: (folder: string | null) => Promise<void>
  /** Whether an open chat suggests the next prompt (`next_prompt`). */
  setNextPrompt: (enabled: boolean) => Promise<void>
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
      newChatsStored,
      setNewChats,
      claudeCode: parseClaudeCodeSettings(current.settings),
      setSkipPermissions,
      setRepositories: async (repositories) =>
        set(await setChatSettings({ repositories })),
      carryOn: parseCarryOnSetting(current.settings),
      setCarryOn,
      goOnAfterRestart: parseGoOnAfterRestart(current.settings),
      setGoOnAfterRestart: async (on: boolean) => {
        const before = current.settings
        const queue = { go_on_after_restart: on }
        if (before) set({ ...before, queue })
        try {
          set(await setChatSettings({ queue }))
        } catch (err) {
          set(before)
          throw err
        }
      },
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
      projectsFolder: parseProjectsFolder(current.settings),
      setProjectsFolder: async (folder: string | null) => {
        set(await setChatSettings({ projects_folder: folder }))
      },
      setNextPrompt: async (enabled: boolean) => {
        set(await setChatSettings({ next_prompt: { enabled } }))
      },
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
  newChatsRequest = 0
  keyRequests.clear()
  set(null)
}
