/**
 * A new chat in a git worktree of its own: the setting as it comes off the
 * wire, which one applies to a chat, and the call that makes the worktree.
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
import {
  type ChatProject,
  getChatSettings,
  listProjects,
  projectOf,
} from '@/lib/backend/projects'
import { getChatCapabilities } from '@/lib/chat-capabilities'
import { functionRegistered } from '@/lib/function-presence'
import { getIiiClient } from '@/lib/iii-client'
import type { Conversation } from '@/types/chat'

export const WORKTREE_CREATE_FUNCTION_ID = 'shell::worktree::create'

/** Outwaits the worker's own limits for a fetch and a checkout. */
const CREATE_TIMEOUT_MS = 660_000

/** The IDE worker's code for a folder in no git repository. */
const NOT_A_REPOSITORY = 'S223'

export interface GlobalWorktrees {
  newChats: boolean
  fromRemote: boolean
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
  /** One sentence the person should read, such as an unreachable remote. */
  note?: string
}

function codeOf(err: unknown): unknown {
  return record(err)?.code
}

/**
 * Make the worktree for a chat that starts in `dir`. Null when `dir` is in no
 * git repository, or the IDE worker is older than the function: such a chat
 * starts in the folder itself. Any other failure throws, because the person
 * expects their checkout to be left alone.
 */
export async function createChatWorktree(
  dir: string,
  start: WorktreeStart,
): Promise<CreatedWorktree | null> {
  if (!(await functionRegistered(WORKTREE_CREATE_FUNCTION_ID))) return null
  const client = await getIiiClient()
  try {
    return await client.call<CreatedWorktree>(
      WORKTREE_CREATE_FUNCTION_ID,
      {
        path: dir,
        from_remote: start.fromRemote,
        ...(start.base ? { base: start.base } : {}),
      },
      { timeoutMs: CREATE_TIMEOUT_MS },
    )
  } catch (err) {
    if (codeOf(err) === NOT_A_REPOSITORY) return null
    throw err
  }
}

/** Worktrees made for a chat whose first message then did not go out. */
const unused = new Map<string, { dir: string; made: CreatedWorktree }>()

/**
 * The worktree a new chat starts in, made now; null when it starts in its
 * folder. Called before the chat's session exists, so that a failure leaves
 * an unsent draft and the retry gets a worktree too, the same one if it was
 * made already.
 */
export async function worktreeForNewChat(
  chat: Pick<
    Conversation,
    'id' | 'draft' | 'parentId' | 'projectId' | 'workingDir' | 'keepFolder'
  >,
): Promise<CreatedWorktree | null> {
  const dir = chat.workingDir
  if (!chat.draft || chat.parentId || chat.keepFolder || !dir) return null
  const made = unused.get(chat.id)
  if (made?.dir === dir) return made.made
  const caps = getChatCapabilities()
  if (!caps.chatSettings) return null
  const [settings, list] = await Promise.all([
    getChatSettings(),
    caps.projects ? listProjects() : { projects: [] },
  ])
  const project = chat.projectId
    ? list.projects.find((p) => p.id === chat.projectId)
    : projectOf(dir, list.projects)
  const start = worktreeStart(parseGlobalWorktrees(settings), project)
  if (!start) return null
  const worktree = await createChatWorktree(dir, start)
  if (worktree) unused.set(chat.id, { dir, made: worktree })
  return worktree
}

/** The chat's first message is on its way: the worktree is in use. */
export function worktreeTaken(chatId: string): void {
  unused.delete(chatId)
}

/** The line in the chat that says where it works. */
export function worktreeNotice(made: CreatedWorktree): string {
  const from = made.base ? `, from ${made.base}` : ''
  const said = `this chat works in its own worktree ${made.folder}, on branch ${made.branch}${from}.`
  return made.note ? `${said} ${made.note}` : said
}
