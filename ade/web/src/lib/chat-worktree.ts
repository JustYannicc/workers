/**
 * A new chat in a git worktree of its own: the setting as it comes off the
 * wire, and which one applies to a chat. `chat-start.ts` makes the worktree.
 *
 * - **Global** (`harness::chat-settings`): `worktrees {new_chats,
 *   from_remote}`. A harness without it leaves the key out, and every control
 *   hides.
 * - **Project** (the record's `worktree`): `{mode: "inherit" | "on" | "off",
 *   base?, from_remote?}`; absent or unreadable is `inherit`.
 *
 * The IDE worker makes the worktree (`shell::worktree::create`), as
 * `<repo>.<branch>` beside the repository.
 */
import type { ChatProject } from '@/lib/backend/projects'
import { diskSize } from '@/lib/worktree-list'

export const WORKTREE_CREATE_FUNCTION_ID = 'shell::worktree::create'
export const WORKTREE_REMOVE_FUNCTION_ID = 'shell::worktree::remove'

export interface GlobalWorktrees {
  newChats: boolean
  fromRemote: boolean
  /** Unused worktrees go after so many days; null never, absent on a harness
      that does not tidy up. */
  tidyAfterDays?: number | null
}

export type WorktreeMode = 'inherit' | 'on' | 'off'

export interface ProjectWorktree {
  mode: WorktreeMode
  /** The branch a worktree starts from; absent is the default branch. */
  base?: string
  /** Fetch it first; absent follows the global setting. */
  from_remote?: boolean
}

function record(raw: unknown): Record<string, unknown> | null {
  return raw && typeof raw === 'object' && !Array.isArray(raw)
    ? (raw as Record<string, unknown>)
    : null
}

/** `worktrees` out of a chat settings answer; null when the harness has none. */
export function parseGlobalWorktrees(
  settings: Record<string, unknown> | null | undefined,
): GlobalWorktrees | null {
  const raw = record(settings?.worktrees)
  if (!raw) return null
  return {
    newChats: raw.new_chats === true,
    fromRemote: raw.from_remote !== false,
    ...('tidy_after_days' in raw
      ? {
          tidyAfterDays:
            typeof raw.tidy_after_days === 'number'
              ? raw.tidy_after_days
              : null,
        }
      : {}),
  }
}

export function parseProjectWorktree(raw: unknown): ProjectWorktree {
  const value = record(raw)
  const mode = value?.mode
  if (!value || (mode !== 'on' && mode !== 'off')) {
    return { mode: 'inherit', ...details(value) }
  }
  return { mode, ...details(value) }
}

function details(
  value: Record<string, unknown> | null,
): Omit<ProjectWorktree, 'mode'> {
  return {
    ...(typeof value?.base === 'string' ? { base: value.base } : {}),
    ...(typeof value?.from_remote === 'boolean'
      ? { from_remote: value.from_remote }
      : {}),
  }
}

/** The project's setting as it is sent: an empty base is the default branch. */
export function sentProjectWorktree(value: ProjectWorktree): ProjectWorktree {
  const { base, ...rest } = value
  const branch = base?.trim()
  return branch ? { ...rest, base: branch } : rest
}

export interface WorktreeStart {
  base?: string
  fromRemote: boolean
}

/** How a new chat's worktree starts, or null when it gets none. */
export function worktreeStart(
  global: GlobalWorktrees | null,
  project: Pick<ChatProject, 'worktree'> | null | undefined,
): WorktreeStart | null {
  if (!global) return null
  const own = parseProjectWorktree(project?.worktree)
  const on = own.mode === 'inherit' ? global.newChats : own.mode === 'on'
  if (!on) return null
  return {
    fromRemote: own.from_remote ?? global.fromRemote,
    ...(own.base ? { base: own.base } : {}),
  }
}

export interface CreatedWorktree {
  path: string
  /** Where the chat works: the folder it was started in, inside the worktree. */
  folder: string
  branch: string
  /** What the branch started from, such as `origin/main`. */
  base?: string
  /** The commit a new branch was made at. */
  commit?: string
  /** What its files take on the disk; none of their own while they are
      `shared` with another copy. */
  disk?: { bytes: number; shared: boolean }
  /** One sentence the person should read, such as an unreachable remote. */
  note?: string
  /** False when the branch had this worktree already. */
  created?: boolean
  /** The folder the chat was started in, and its project. */
  origin?: { dir: string; project: ChatProject | null }
}

/** The line in the chat that says where it works. */
export function worktreeNotice(made: CreatedWorktree): string {
  // Several chats on one question start from a commit, which is long.
  const base = made.base?.replace(/^([0-9a-f]{10})[0-9a-f]{30}$/, '$1')
  const from = base ? `, from ${base}` : ''
  const said = [
    `this chat works in its own worktree ${made.folder}, on branch ${made.branch}${from}.`,
  ]
  if (made.disk && !made.disk.shared)
    said.push(
      `Its files take ${diskSize(made.disk.bytes)} on the disk; packages and builds come on top.`,
    )
  if (made.note) said.push(made.note)
  return said.join(' ')
}
