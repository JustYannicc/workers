import type { Conversation } from '@/types/chat'

/**
 * The branch checked out where a chat works, as the harness keeps it in the
 * session's metadata (`git`), so the list asks nothing. What it read in another
 * folder says nothing about this one, and without a branch it keeps none.
 */
export function chatBranch({
  sessionMetadata,
  workingDir,
}: Pick<Conversation, 'sessionMetadata' | 'workingDir'>): string | null {
  const git = sessionMetadata?.git
  if (typeof git !== 'object' || git === null) return null
  const { folder, branch } = git as Record<string, unknown>
  if (!workingDir || folder !== workingDir) return null
  return typeof branch === 'string' && branch.trim() ? branch.trim() : null
}
