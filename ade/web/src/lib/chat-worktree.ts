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
import {
  getChatCapabilities,
  refreshChatCapabilities,
} from '@/lib/chat-capabilities'
import { errText } from '@/lib/errors'
import { getIiiClient } from '@/lib/iii-client'
import type { Conversation } from '@/types/chat'

export const WORKTREE_CREATE_FUNCTION_ID = 'shell::worktree::create'

/** Outwaits the worker's own limits for a fetch and a checkout. */
const CREATE_TIMEOUT_MS = 660_000

/** The IDE worker's code for a folder it can make no worktree of. */
const NO_WORKTREE = 'S223'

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

/** Where a new chat starts working. */
export interface ChatStart {
  /** Its own worktree; null when it works in the folder it was given. */
  worktree: CreatedWorktree | null
  /** The project it belongs to: a worktree lies outside the project's folder. */
  projectId?: string
  /** What the person should read before the agent begins. */
  notice?: string
}

/** Whether the IDE worker can make worktrees. The function is internal. */
async function canMakeWorktrees(): Promise<boolean> {
  const client = await getIiiClient()
  const answer = await client.call<{ functions?: { function_id?: unknown }[] }>(
    'engine::functions::list',
    { prefix: WORKTREE_CREATE_FUNCTION_ID, include_internal: true },
  )
  return (answer?.functions ?? []).some(
    (row) => row.function_id === WORKTREE_CREATE_FUNCTION_ID,
  )
}

const inFolder = (why: string) =>
  `this chat works in the folder itself, without a worktree: ${why}.`

/** Make the worktree. Only "none can be made here" is an answer; any other
    failure throws, so that nothing runs in the person's own checkout. */
async function start(
  dir: string,
  how: WorktreeStart,
): Promise<Pick<ChatStart, 'worktree' | 'notice'>> {
  if (!(await canMakeWorktrees())) {
    return {
      worktree: null,
      notice: inFolder('the IDE worker is missing or too old to make one'),
    }
  }
  const client = await getIiiClient()
  try {
    const worktree = await client.call<CreatedWorktree>(
      WORKTREE_CREATE_FUNCTION_ID,
      {
        path: dir,
        from_remote: how.fromRemote,
        ...(how.base ? { base: how.base } : {}),
      },
      { timeoutMs: CREATE_TIMEOUT_MS },
    )
    return { worktree, notice: worktreeNotice(worktree) }
  } catch (err) {
    if (record(err)?.code !== NO_WORKTREE) throw err
    const why = errText(err)
    // A plain folder never had a worktree to miss.
    return why.includes('not in a git repository')
      ? { worktree: null }
      : { worktree: null, notice: inFolder(why) }
  }
}

/** One start per chat: a second send, or a retry, gets the same worktree. */
const starts = new Map<string, { dir: string; start: Promise<ChatStart> }>()

/**
 * Where a new chat works, with its worktree made now if it gets one; null
 * for a chat that has started or keeps its folder. Called before the chat's
 * session exists, so that a failure leaves an unsent draft and the next try
 * makes a worktree again.
 */
export function startNewChat(
  chat: Pick<
    Conversation,
    'id' | 'draft' | 'parentId' | 'projectId' | 'workingDir' | 'keepFolder'
  >,
): Promise<ChatStart | null> {
  const dir = chat.workingDir
  if (!chat.draft || chat.parentId || chat.keepFolder || !dir)
    return Promise.resolve(null)
  const known = starts.get(chat.id)
  if (known?.dir === dir) return known.start
  const made = decide(dir, chat.projectId)
  starts.set(chat.id, { dir, start: made })
  made.catch(() => {
    if (starts.get(chat.id)?.start === made) starts.delete(chat.id)
  })
  return made
}

async function decide(dir: string, chosen?: string): Promise<ChatStart> {
  // A list read before the harness was up knows nothing of its settings.
  let caps = getChatCapabilities()
  if (!caps.chatSettings) caps = await refreshChatCapabilities()
  if (!caps.loaded) throw new Error('the engine did not answer. Try again')
  if (!caps.chatSettings) return { worktree: null }
  const [settings, list] = await Promise.all([
    getChatSettings(),
    caps.projects ? listProjects() : { projects: [] },
  ])
  const project = chosen
    ? list.projects.find((p) => p.id === chosen)
    : projectOf(dir, list.projects)
  const how = worktreeStart(parseGlobalWorktrees(settings), project)
  if (!how) return { worktree: null }
  const projectId = chosen ?? project?.id
  return { ...(await start(dir, how)), ...(projectId ? { projectId } : {}) }
}

/** The line in the chat that says where it works. */
export function worktreeNotice(made: CreatedWorktree): string {
  const from = made.base ? `, from ${made.base}` : ''
  const said = `this chat works in its own worktree ${made.folder}, on branch ${made.branch}${from}.`
  return made.note ? `${said} ${made.note}` : said
}
