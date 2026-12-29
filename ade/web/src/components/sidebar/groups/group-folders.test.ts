import { expect, it } from 'vitest'
import type { Conversation } from '@/types/chat'
import { groupFolders } from './use-list-groups'

// Prevents: "New chat in group" that works in another chat's own worktree.
it("offers the repository's folder, not a chat's worktree of it", () => {
  const node = (more: Partial<Conversation>) =>
    ({ conversation: more, children: [] }) as never
  const roots = [
    node({ workingDir: '/w/notes.chat-775215fd', keepFolder: true }),
    node({ workingDir: '/w/notes/' }),
    node({ workingDir: '/w/shop.chat-0123abcd/web', keepFolder: true }),
    node({ workingDir: null }),
  ]
  expect(groupFolders({ roots })).toEqual(['/w/notes', '/w/shop/web'])
})
