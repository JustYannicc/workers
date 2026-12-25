/**
 * A chat that has started moves into a worktree of its own: made from the
 * commit its folder is at, so that the agent finds the code it knows. What is
 * not committed stays in the folder it leaves.
 */
import {
  type CreatedWorktree,
  WORKTREE_CREATE_FUNCTION_ID,
} from '@/lib/chat-worktree'
import { getIiiClient } from '@/lib/iii-client'

/** Outwaits the worker's own limit for a checkout. */
const CREATE_TIMEOUT_MS = 660_000

export interface MoveStart {
  dir: string
  commit: string
  /** Files with changes that stay behind. */
  uncommitted: number
}

async function git(dir: string, args: string[]): Promise<string> {
  const client = await getIiiClient()
  const out = await client.call<{
    exit_code: number | null
    stdout: string
    stderr: string
  }>('shell::exec', { command: 'git', args, cwd: dir, timeout_ms: 30_000 })
  if (out.exit_code !== 0)
    throw new Error(out.stderr.trim() || `git ${args[0]} did not answer`)
  return out.stdout
}

/** What a move from `dir` starts from, read before the person is asked. */
export async function readMoveStart(dir: string): Promise<MoveStart> {
  const [commit, status] = await Promise.all([
    git(dir, ['rev-parse', '--verify', 'HEAD^{commit}']),
    git(dir, [
      '--no-optional-locks',
      'status',
      '--porcelain',
      '--no-renames',
      '--untracked-files=normal',
    ]),
  ])
  return {
    dir,
    commit: commit.trim(),
    uncommitted: status.split('\n').filter(Boolean).length,
  }
}

/** The question before a move that leaves changes behind; null without any. */
export function moveQuestion(start: MoveStart): string | null {
  const { uncommitted } = start
  if (uncommitted === 0) return null
  const what =
    uncommitted === 1
      ? 'One file has changes that are not committed. They stay'
      : `${uncommitted} files have changes that are not committed. They stay`
  return `${what} in the folder the chat leaves; the new worktree starts from the last commit.`
}

export async function createMoveWorktree(
  start: MoveStart,
): Promise<CreatedWorktree> {
  const client = await getIiiClient()
  return client.call<CreatedWorktree>(
    WORKTREE_CREATE_FUNCTION_ID,
    { path: start.dir, base: start.commit, from_remote: false },
    { timeoutMs: CREATE_TIMEOUT_MS },
  )
}
