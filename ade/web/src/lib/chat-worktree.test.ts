import { beforeEach, expect, it, vi } from 'vitest'

const mocks = vi.hoisted(() => ({
  call: vi.fn<(id: string, payload: unknown) => Promise<unknown>>(),
  functions: ['shell::worktree::create'],
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({ call: mocks.call }),
}))

import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import {
  parseGlobalWorktrees,
  startNewChat,
  worktreeNotice,
  worktreeStart,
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
  mocks.functions = ['shell::worktree::create']
  settings = { worktrees: { new_chats: true, from_remote: true } }
  project = { id: 'prj_a', name: 'acme', folders: ['/w/acme'] }
  create = async () => made
  setChatCapabilitiesForTests({ chatSettings: true, projects: true })
  mocks.call.mockReset().mockImplementation(async (id, payload) => {
    // The engine lists an internal function only to who asks for those.
    if (id === 'engine::functions::list')
      return {
        functions: (payload as { include_internal?: boolean }).include_internal
          ? mocks.functions.map((function_id) => ({ function_id }))
          : [],
      }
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
  // Two sends at once, and a retry later, work in the same one.
  const [a, b] = await Promise.all([startNewChat(first), startNewChat(first)])
  expect(a).toMatchObject({ worktree: made, projectId: 'prj_a' })
  expect(b).toBe(a)
  expect(await startNewChat(first)).toBe(a)
  expect(created()).toHaveLength(1)
  expect(created()[0][1]).toEqual({
    path: '/w/acme/web',
    from_remote: true,
    base: 'dev',
  })
})

it('leaves every other chat in its folder', async () => {
  for (const other of [
    chat({ draft: false }),
    chat({ parentId: 'c-parent' }),
    chat({ workingDir: null }),
    chat({ keepFolder: true }),
  ]) {
    expect(await startNewChat(other)).toBeNull()
  }
  project.worktree = { mode: 'off' }
  expect(await startNewChat(chat())).toEqual({ worktree: null })
  expect(created()).toHaveLength(0)
})

it('fails, and tries again, on anything but a folder that can have none', async () => {
  create = () => Promise.reject({ code: 'S216', message: 'dubious ownership' })
  const first = chat()
  await expect(startNewChat(first)).rejects.toMatchObject({ code: 'S216' })
  create = async () => made
  expect(await startNewChat(first)).toMatchObject({ worktree: made })
})

it('says why a chat works in the folder itself, except for a plain folder', async () => {
  create = () =>
    Promise.reject({ code: 'S223', message: '/w is not in a git repository' })
  expect((await startNewChat(chat()))?.notice).toBeUndefined()
  create = () =>
    Promise.reject({
      code: 'S223',
      message: 'the repository has no commit yet',
    })
  expect((await startNewChat(chat()))?.notice).toContain('no commit yet')
  mocks.functions = []
  const old = await startNewChat(chat())
  expect(old?.worktree).toBeNull()
  expect(old?.notice).toContain('too old')
})

it('sends nothing while it cannot tell what the settings are', async () => {
  setChatCapabilitiesForTests({ loaded: false, chatSettings: false })
  await expect(startNewChat(chat())).rejects.toThrow(/did not answer/)
  // A harness without the setting: as before.
  setChatCapabilitiesForTests({ chatSettings: false })
  expect(await startNewChat(chat())).toEqual({ worktree: null })
})

it('says where the chat works, and what the worker had to say', () => {
  expect(worktreeNotice(made)).toBe(
    'this chat works in its own worktree /w/acme.chat-1/web, on branch chat-1, from origin/main.',
  )
  expect(
    worktreeNotice({ ...made, note: 'origin could not be reached.' }),
  ).toMatch(/origin could not be reached\.$/)
})
