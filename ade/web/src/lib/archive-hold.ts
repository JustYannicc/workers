import { isAwaitingAnswer } from '@/lib/chat-activity'
import type { ConvNode } from '@/lib/conversation-tree'

/**
 * What speaks against archiving a chat: it or one of its sub-agents is at
 * `work`, or `asks` the person something. The engine stops neither, but the
 * list would no longer show them.
 */
export type ArchiveHold = 'work' | 'asks'

export function archiveHold(node: ConvNode): ArchiveHold | undefined {
  const { conversation: c, children } = node
  const asks = c.needsYou !== undefined || isAwaitingAnswer(c)
  if (c.status === 'working' && !asks) return 'work'
  const below = children.map(archiveHold)
  if (below.includes('work')) return 'work'
  return asks || below.includes('asks') ? 'asks' : undefined
}
