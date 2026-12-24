import { beforeEach, expect, it, vi } from 'vitest'

const mocks = vi.hoisted(() => ({
  call: vi.fn<(id: string, payload: unknown) => Promise<unknown>>(),
  registered: true,
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({ call: mocks.call }),
}))
vi.mock('@/lib/function-presence', () => ({
  functionRegistered: async () => mocks.registered,
}))

import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import {
  parseGlobalWorktrees,
  worktreeForNewChat,
  worktreeNotice,
  worktreeStart,
  worktreeTaken,
} from './chat-worktree'

const made = {
  path: '/w/acme.chat-1',
  folder: '/w/acme.chat-1/web',
  branch: 'chat-1',
  base: 'origin/main',
}
let settings: unknown
let project: Record<string, unknown>
let create: () => Promise<unknown>
let chats = 0
const chat = (over = {}) => ({
  id: `c-${++chats}`,
  draft: true,
  workingDir: '/w/acme/web',
  ...over,
})
const created = () =>
  mocks.call.mock.calls.filter(([id]) => id === 'shell::worktree::create')

beforeEach(() => {
  mocks.registered = true
  settings = { worktrees: { new_chats: true, from_remote: true } }
  project = { id: 'prj_a', name: 'acme', folders: ['/w/acme'] }
  create = async () => made
  setChatCapabilitiesForTests({ chatSettings: true, projects: true })
  mocks.call.mockReset().mockImplementation(async (id) => {
    if (id === 'harness::chat-settings::get') return settings
    if (id === 'harness::projects::list')
      return { version: 2, revision: 1, projects: [project] }
    return create()
  })
})

it('lets the project decide, and the global setting where it inherits', () => {
  const on = { newChats: true, fromRemote: true }
  const off = { newChats: false, fromRemote: true }
  expect(worktreeStart(on, null)).toEqual({ fromRemote: true })
  expect(worktreeStart(off, null)).toBeNull()
  expect(worktreeStart(on, { worktree: { mode: 'off' } })).toBeNull()
  expect(
    worktreeStart(off, {
      worktree: { mode: 'on', base: 'dev', from_remote: false },
    }),
  ).toEqual({ base: 'dev', fromRemote: false })
  expect(worktreeStart(on, { worktree: 'nonsense' })).toEqual({
    fromRemote: true,
  })
  // A harness without the setting: no worktrees, whatever a record says.
  expect(parseGlobalWorktrees({})).toBeNull()
  expect(worktreeStart(null, { worktree: { mode: 'on' } })).toBeNull()
})

it("makes one worktree for a new chat, from its folder and its project's base", async () => {
  project.worktree = { mode: 'inherit', base: 'dev' }
  const first = chat()
  expect(await worktreeForNewChat(first)).toEqual(made)
  expect(created()[0][1]).toEqual({
    path: '/w/acme/web',
    from_remote: true,
    base: 'dev',
  })
  // The message did not go out: the retry works in the same one.
  expect(await worktreeForNewChat(first)).toEqual(made)
  expect(created()).toHaveLength(1)
  worktreeTaken(first.id)
  await worktreeForNewChat(first)
  expect(created()).toHaveLength(2)
})

it('leaves every other chat in its folder', async () => {
  for (const other of [
    chat({ draft: false }),
    chat({ parentId: 'c-parent' }),
    chat({ workingDir: null }),
    chat({ keepFolder: true }),
  ]) {
    expect(await worktreeForNewChat(other)).toBeNull()
  }
  project.worktree = { mode: 'off' }
  expect(await worktreeForNewChat(chat())).toBeNull()
  expect(created()).toHaveLength(0)
})

it('starts in the folder where no worktree can be made, and fails on anything else', async () => {
  create = () => Promise.reject({ code: 'S223', message: 'no repository' })
  expect(await worktreeForNewChat(chat())).toBeNull()
  create = () => Promise.reject({ code: 'S213', message: 'already exists' })
  await expect(worktreeForNewChat(chat())).rejects.toMatchObject({
    code: 'S213',
  })
  mocks.registered = false
  expect(await worktreeForNewChat(chat())).toBeNull()
})

it('says where the chat works, and what the worker had to say', () => {
  expect(worktreeNotice(made)).toBe(
    'this chat works in its own worktree /w/acme.chat-1/web, on branch chat-1, from origin/main.',
  )
  expect(
    worktreeNotice({ ...made, note: 'origin could not be reached.' }),
  ).toMatch(/origin could not be reached\.$/)
})
