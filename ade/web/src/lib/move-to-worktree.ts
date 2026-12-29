/**
 * A chat that has started moves into a worktree of its own: made from the
 * commit its folder is at, so that the agent finds the code it knows. What is
 * not committed stays in the folder it leaves.
 *
 * It takes as long as a checkout. Meanwhile the chat counts as starting: this
 * page sends nothing to it, in whichever view, and Stop ends the wait. What
 * another client does is looked at once more before the chat moves.
 */
import type { ChatProject } from '@/lib/backend/projects'
import {
  beginChatStart,
  isChatStarting,
  whileMakingWorktree,
} from '@/lib/chat-start'
import {
  type CreatedWorktree,
  WORKTREE_CREATE_FUNCTION_ID,
} from '@/lib/chat-worktree'
import { errText } from '@/lib/errors'
import {
  DEFAULT_HARNESS_ID,
  getHarnessCatalog,
  harnessEntry,
} from '@/lib/harnesses'
import { getIiiClient } from '@/lib/iii-client'
import { projectOfChat } from '@/lib/project-scripts'
import { isOpen, scriptRunsOf } from '@/lib/script-runs'
import { isSending } from '@/lib/sends-under-way'
import type { Conversation } from '@/types/chat'

/** Outwaits the worker's own limit for a checkout. */
const CREATE_TIMEOUT_MS = 660_000

export type MovedChat = Pick<
  Conversation,
  | 'id'
  | 'draft'
  | 'harness'
  | 'parentId'
  | 'projectId'
  | 'sessionMetadata'
  | 'status'
  | 'workingDir'
>

interface MoveStart {
  commit: string
  /** Git's own lines about files that are not committed. */
  changes: string
}

async function git(dir: string, args: string[]): Promise<string> {
  const client = await getIiiClient()
  const out = await client.call<{
    exit_code: number | null
    stdout: string
    stderr: string
  }>('shell::exec', { command: 'git', args, cwd: dir, timeout_ms: 30_000 })
  if (out.exit_code === 0) return out.stdout
  if (out.exit_code === null) throw new Error('git did not answer in time')
  const why = out.stderr.trim()
  if (/not a git repository/i.test(why))
    throw new Error('its folder is in no git repository')
  if (/needed a single revision/i.test(why))
    throw new Error('its repository has no commit yet')
  throw new Error(why || 'git did not say why')
}

/** What a move from `dir` starts from. */
async function readMoveStart(dir: string): Promise<MoveStart> {
  const [commit, changes] = await Promise.all([
    git(dir, ['rev-parse', '--verify', 'HEAD^{commit}']),
    git(dir, [
      '--no-optional-locks',
      'status',
      '--porcelain',
      '--no-renames',
      '--untracked-files=all',
    ]),
  ])
  return { commit: commit.trim(), changes }
}

/** The question before a move that leaves changes behind; null without any. */
export function moveQuestion(changes: string): string | null {
  const files = changes.split('\n').filter(Boolean).length
  if (files === 0) return null
  const what =
    files === 1
      ? 'One file has changes that are not committed. They stay'
      : `${files} files have changes that are not committed. They stay`
  return `${what} in the folder the chat leaves, and so do files git ignores. The new worktree starts from the last commit.`
}

/**
 * Whether the chat's agent works in the chat's folder of each turn. iii's loop
 * does, and so do the agents of the acp worker; another harness says so itself.
 * Where it doesn't, a moved chat would show one folder while its agent writes in
 * the other.
 */
const followsFolder = (harness = DEFAULT_HARNESS_ID) =>
  harness === DEFAULT_HARNESS_ID ||
  harness.startsWith('acp-') ||
  harnessEntry(getHarnessCatalog(), harness).capabilities.follows_folder ===
    true

/** Why the chat can't move now; null when it can. `ours`: it waits for this move. */
export function whyNotMovable(
  chat: MovedChat | undefined,
  isArchived: (id: string) => boolean,
  ours = false,
): string | null {
  if (!chat) return 'it was deleted, or its pane was closed'
  if (chat.draft || chat.parentId || !chat.workingDir)
    return 'it has no folder of its own to move from'
  if (!followsFolder(chat.harness))
    return 'its agent stays in the folder it started in'
  if (isArchived(chat.id)) return 'the chat was archived'
  if (chat.sessionMetadata?.read_only === true) return 'the chat only reads'
  if (chat.status === 'working' || isSending(chat.id))
    return 'the chat is working'
  if (!ours && isChatStarting(chat.id)) return 'the chat is still starting'
  // A setup script that asks or runs belongs to the folder it was started for.
  if (scriptRunsOf(chat.id).some(isOpen))
    return 'a script of the project runs or waits for an answer in it'
  return null
}

async function createWorktree(
  dir: string,
  commit: string,
): Promise<CreatedWorktree> {
  const client = await getIiiClient()
  try {
    return await client.call<CreatedWorktree>(
      WORKTREE_CREATE_FUNCTION_ID,
      { path: dir, base: commit, from_remote: false },
      { timeoutMs: CREATE_TIMEOUT_MS },
    )
  } catch (err) {
    const why = errText(err).replace(/^S\d+: /, '')
    // The worker may finish what nobody waits for any more.
    const late = /timed? ?out|timeout/i.test(why)
    throw new Error(
      late
        ? 'making the worktree took too long. It may be there all the same'
        : why,
    )
  }
}

export interface MoveDeps {
  /** The chat as it is now; undefined once it is gone. */
  chat: () => MovedChat | undefined
  /** Null while they are not known. */
  projects: () => readonly ChatProject[] | null
  isArchived: (id: string) => boolean
  ask: (question: string) => Promise<boolean>
  /** Put the chat into its new folder. */
  apply: (
    made: CreatedWorktree,
    from: string,
    project: ChatProject | null,
  ) => void
  tell: (text: string) => void
}

const STOPPED = 'stopped: the chat stays in its folder.'

/** Move the chat, or say in it why not. Never rejects. */
export async function moveToWorktree(
  chatId: string,
  deps: MoveDeps,
): Promise<void> {
  const not = whyNotMovable(deps.chat(), deps.isArchived)
  if (not) {
    deps.tell(`the chat stays in its folder: ${not}.`)
    return
  }
  const from = deps.chat()?.workingDir as string
  const move = beginChatStart(chatId)
  if (!move) return
  let stopped = false
  void move.stopped.then(() => {
    stopped = true
  })
  const orStopped = <T>(work: Promise<T>) => Promise.race([work, move.stopped])
  try {
    if (deps.projects() === null)
      throw new Error('the projects are still being read. Try again')
    const start = await orStopped(readMoveStart(from))
    if (start !== 'stopped') {
      const question = moveQuestion(start.changes)
      if (question !== null && !(await deps.ask(question))) return
    }
    if (start === 'stopped' || stopped) {
      deps.tell(STOPPED)
      return
    }
    const making = whileMakingWorktree(chatId, () =>
      createWorktree(from, start.commit),
    )
    const made = await orStopped(making)
    if (made === 'stopped') {
      deps.tell(STOPPED)
      // The worker goes on all the same.
      void making.then(
        ({ path }) => deps.tell(`the worktree nobody uses now is ${path}.`),
        () => undefined,
      )
      return
    }
    const looked = await orStopped(whyItStays(from, start, deps))
    const stays = looked === 'stopped' || stopped ? 'you stopped it' : looked
    if (stays) {
      deps.tell(
        `the chat stays in its folder: ${stays}. The new worktree is ${made.path}.`,
      )
      return
    }
    const chat = deps.chat()
    if (chat) deps.apply(made, from, projectOfChat(chat, deps.projects() ?? []))
  } catch (err) {
    deps.tell(`the chat stays in its folder: ${errText(err)}`)
  } finally {
    move.end()
  }
}

/** Looked at again once the worktree is there: that can take minutes. */
async function whyItStays(
  from: string,
  start: MoveStart,
  deps: MoveDeps,
): Promise<string | null> {
  const now = await readMoveStart(from)
  if (now.commit !== start.commit || now.changes !== start.changes)
    return 'files in it changed meanwhile, and the new worktree does not have that'
  // Last, with nothing to wait for between this look and the move.
  const chat = deps.chat()
  if (chat && chat.workingDir !== from)
    return 'it was given another folder meanwhile'
  if (deps.projects() === null) return 'the projects can no longer be read'
  return whyNotMovable(chat, deps.isArchived, true)
}
