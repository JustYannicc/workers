/**
 * Which shell this page booted (`shellForHash`): one surface alone, one
 * chat's window or the workspace. They never share a document, so an address
 * that names another one reloads the page (`main.tsx`).
 */

import { shellForHash } from '@/hooks/use-hash-route'
import { chatWindowSession } from '@/lib/chat-window-identity'
import { deepLinkScreen } from '@/lib/workspace-tabs'

export function bootShell(hash: string): string {
  const chat = chatWindowSession()
  return chat === null ? (shellForHash(hash) ?? 'app') : `chat:${chat}`
}

export function leavesShell(shell: string, hash: string): boolean {
  // A deep link in a chat's window is a command, not a new address: App opens
  // the screen, in the main window if there is one.
  if (shell.startsWith('chat:') && deepLinkScreen(hash) !== null) return false
  const now = shellForHash(hash)
  return now !== null && now !== shell
}
