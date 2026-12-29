/**
 * The git worktrees the IDE worker made for chats, with what each one takes on
 * the disk, and taking one away. The worker judges what may go
 * (`shell::worktree::remove`): one with something that is nowhere else stays.
 */
import { errText } from '@/lib/errors'
import { getIiiClient } from '@/lib/iii-client'

/** Outwaits the worker, which looks at every file of a large checkout. */
const LOOK_TIMEOUT_MS = 60_000
const REMOVE_TIMEOUT_MS = 660_000
/** The IDE worker's code for a worktree that would lose something. */
const STAYS = 'S224'

export interface ChatWorktree {
  path: string
  branch?: string
  last_used_at?: number
  folder_gone?: boolean
}

export interface WorktreeUsage {
  /** What removing it would give back. */
  frees_bytes: number
  /** Files it shares by name with a package store: they stay. */
  linked_bytes: number
  /** On a disk that shares blocks nobody can tell how much is its own. */
  at_most: boolean
  /** The worker looked at every file. */
  complete: boolean
}

/**
 * The worktrees of the repositories `folders` are in, the longest unused
 * first, and why a folder could not be asked. One in no repository has none.
 */
export async function listChatWorktrees(
  folders: readonly string[],
): Promise<{ worktrees: ChatWorktree[]; missed: string | null }> {
  const client = await getIiiClient()
  const answers = await Promise.allSettled(
    folders.map((path) =>
      client.call<{ worktrees: ChatWorktree[] }>('shell::worktree::list', {
        path,
      }),
    ),
  )
  const found = new Map<string, ChatWorktree>()
  for (const answer of answers)
    if (answer.status === 'fulfilled')
      for (const worktree of answer.value.worktrees)
        found.set(worktree.path, worktree)
  const failed = answers.find(
    (answer) =>
      answer.status === 'rejected' &&
      (answer.reason as { code?: unknown } | null)?.code !== 'S223',
  )
  return {
    worktrees: [...found.values()].sort(
      (a, b) => (a.last_used_at ?? 0) - (b.last_used_at ?? 0),
    ),
    missed: failed?.status === 'rejected' ? errText(failed.reason) : null,
  }
}

export async function worktreeUsage(path: string): Promise<WorktreeUsage> {
  const client = await getIiiClient()
  return client.call<WorktreeUsage>(
    'shell::worktree::usage',
    { path },
    { timeoutMs: LOOK_TIMEOUT_MS },
  )
}

/** Null when it went; otherwise why it stays, for the person. */
export async function removeChatWorktree(path: string): Promise<string | null> {
  const client = await getIiiClient()
  try {
    await client.call(
      'shell::worktree::remove',
      { path },
      { timeoutMs: REMOVE_TIMEOUT_MS },
    )
    return null
  } catch (err) {
    const why = errText(err)
    if ((err as { code?: unknown } | null)?.code !== STAYS)
      return `could not be removed: ${why}`
    // The worker names the folder first, which the person has in front of them.
    return `stays: ${why.split(`${path} stays: `).at(-1)}`
  }
}

/** 1.2 GB, in the steps a disk is spoken of. */
export function diskSize(bytes: number): string {
  const mb = bytes / 1024 ** 2
  if (mb < 1) return 'under 1 MB'
  return mb < 1000 ? `${Math.round(mb)} MB` : `${(mb / 1024).toFixed(1)} GB`
}

export function usageText(usage: WorktreeUsage): string {
  // Neither bound holds when it did not see every file of a shared disk.
  const how = usage.complete
    ? usage.at_most
      ? 'up to '
      : ''
    : usage.at_most
      ? 'about '
      : 'at least '
  const shared =
    usage.linked_bytes >= 1024 ** 2
      ? `, ${diskSize(usage.linked_bytes)} shared with a package store`
      : ''
  return `takes ${how}${diskSize(usage.frees_bytes)}${shared}`
}
