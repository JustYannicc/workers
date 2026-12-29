import { beforeEach, expect, it, vi } from 'vitest'

const mocks = vi.hoisted(() => ({
  call: vi.fn<(id: string, payload: unknown) => Promise<unknown>>(),
  functions: [] as string[],
  prefill: null as string | null,
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({ call: mocks.call }),
}))
vi.mock('@/lib/working-dir', () => ({
  fetchNewChatWorkingDir: async () => mocks.prefill,
}))

import type { UserMessage } from '@/types/chat'
import { setChatCapabilitiesForTests } from './chat-capabilities'
import {
  beginChatStart,
  chatStarted,
  isChatStarting,
  isMakingWorktree,
  onChatStarts,
  startingMessage,
  startNewChat,
  stopChatStart,
  whatStopLeft,
} from './chat-start'

const CREATE = 'shell::worktree::create'
const CANCEL = 'shell::worktree::setup::cancel'
const HARNESS = ['harness::chat-settings::get', 'harness::projects::create']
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
const created = () => mocks.call.mock.calls.filter(([id]) => id === CREATE)
const plain = { folder: '/w/acme/web', worktree: null }

beforeEach(() => {
  mocks.functions = [...HARNESS, 'shell::exec', CREATE]
  mocks.prefill = null
  settings = { worktrees: { new_chats: true, from_remote: true } }
  project = { id: 'prj_a', name: 'acme', folders: ['/w/acme'] }
  create = async () => made
  mocks.call.mockReset().mockImplementation(async (id, payload) => {
    if (id === 'engine::functions::list') {
      // The engine lists an internal function only to who asks for those.
      const ask = payload as { prefix: string; include_internal?: boolean }
      return {
        functions: mocks.functions
          .filter((f) => ask.include_internal && f.startsWith(ask.prefix))
          .map((function_id) => ({ function_id })),
      }
    }
    if (id === 'harness::chat-settings::get') return settings
    if (id === 'harness::projects::list')
      return { version: 2, revision: 1, projects: [project] }
    if (id === CANCEL) return { cancelled: true, setup: null }
    return create()
  })
})

it('makes one worktree for a new chat, from its folder', async () => {
  const first = chat()
  // Two sends at once, and a retry later, work in the same one.
  const [a, b] = await Promise.all([startNewChat(first), startNewChat(first)])
  expect(a).toMatchObject({
    folder: made.folder,
    worktree: made,
    projectId: 'prj_a',
  })
  expect(b).toBe(a)
  expect(await startNewChat(first)).toBe(a)
  expect(created()).toHaveLength(1)
  expect(created()[0][1]).toEqual({
    path: '/w/acme/web',
    from_remote: true,
  })
  // Taken: whatever this id starts next is not in there.
  chatStarted(first.id)
  await startNewChat(first)
  expect(created()).toHaveLength(2)
})

it('decides again when the folder, the project or the setting changed', async () => {
  project.worktree = { mode: 'off' }
  const first = chat()
  expect(await startNewChat(first)).toEqual(plain)
  project.worktree = { mode: 'on' }
  expect(await startNewChat(first)).toMatchObject({ worktree: made })
  await startNewChat({ ...first, workingDir: '/w/acme/api' })
  expect(created()).toHaveLength(2)
})

it('says so while the worktree is being made, and not longer', async () => {
  let ready = (_: unknown) => {}
  create = () => new Promise((resolve) => (ready = resolve))
  const first = chat()
  const start = startNewChat(first)
  await vi.waitFor(() => expect(isMakingWorktree(first.id)).toBe(true))
  ready(made)
  await start
  expect(isMakingWorktree(first.id)).toBe(false)
  create = () => Promise.reject(new Error('disk full'))
  const other = chat()
  await expect(startNewChat(other)).rejects.toThrow('disk full')
  expect(isMakingWorktree(other.id)).toBe(false)
})

it('does not need the projects on a harness without the setting', async () => {
  settings = {}
  const answer = mocks.call.getMockImplementation()
  mocks.call.mockImplementation(async (id, payload) => {
    if (id === 'harness::projects::list') throw new Error('cannot be read')
    return answer?.(id, payload)
  })
  expect(await startNewChat(chat())).toEqual(plain)
})

it('leaves every other chat in its folder', async () => {
  for (const other of [
    chat({ draft: false }),
    chat({ parentId: 'c-parent' }),
    chat({ keepFolder: true }),
    chat({ workingDir: null, noProject: true }),
  ]) {
    expect(await startNewChat(other)).toBeNull()
  }
  expect(created()).toHaveLength(0)
})

it('waits for the folder a new chat gets, and never starts without one', async () => {
  mocks.prefill = '/w/acme'
  await startNewChat(chat({ workingDir: null }))
  expect(created()[0][1]).toMatchObject({ path: '/w/acme' })
  mocks.prefill = null
  await expect(startNewChat(chat({ workingDir: null }))).rejects.toThrow(
    /no folder/,
  )
  // Without worktrees that is a chat without a folder, as before.
  settings = {}
  expect(await startNewChat(chat({ workingDir: null }))).toEqual({
    folder: null,
    worktree: null,
  })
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
  expect(await startNewChat(chat())).toEqual(plain)
  create = () =>
    Promise.reject({
      code: 'S223',
      message: 'the repository has no commit yet',
    })
  expect((await startNewChat(chat()))?.notice).toMatch(
    /without a worktree: the repository has no commit yet\.$/,
  )
})

it('tells a worker that is away from one that is too old', async () => {
  mocks.functions = [...HARNESS, 'shell::exec']
  const old = await startNewChat(chat())
  expect(old).toMatchObject(plain)
  expect(old?.notice).toContain('too old')
  mocks.functions = HARNESS
  await expect(startNewChat(chat())).rejects.toThrow(/IDE worker is not there/)
  mocks.functions = []
  await expect(startNewChat(chat())).rejects.toThrow(/harness is not there/)
  // A harness without the settings: as before.
  mocks.functions = ['harness::send']
  expect(await startNewChat(chat())).toEqual(plain)
})

it('lets one send start a chat, and Stop end the wait', async () => {
  const heard = vi.fn()
  const off = onChatStarts(heard)
  const message: UserMessage = {
    id: 'm',
    role: 'user',
    content: 'Go',
    createdAt: 1,
  }
  const begun = beginChatStart('c-x', message)
  expect(beginChatStart('c-x', message)).toBeNull()
  expect(startingMessage('c-x')).toBe(message)
  expect(isChatStarting('c-x')).toBe(true)
  expect(stopChatStart('c-x')).toBe(true)
  expect(await begun?.stopped).toBe('stopped')
  begun?.end()
  expect(isChatStarting('c-x')).toBe(false)
  expect(startingMessage('c-x')).toBeUndefined()
  expect(stopChatStart('c-x')).toBe(false)
  expect(heard).toHaveBeenCalledTimes(2)
  off()
})

it('waits for a harness that is coming up, and takes an old one as it is', async () => {
  mocks.functions = ['harness::send', CREATE]
  expect(await startNewChat(chat())).toEqual(plain)
  setChatCapabilitiesForTests({ chatSettings: true })
  await expect(startNewChat(chat())).rejects.toThrow('still starting')
  setChatCapabilitiesForTests(null)
  expect(created()).toHaveLength(0)
})

it('does what was picked for the chat, whatever the settings say', async () => {
  project.worktree = { mode: 'on' }
  expect(await startNewChat(chat({ ownWorktree: false }))).toEqual(plain)
  expect(created()).toHaveLength(0)
  project.worktree = { mode: 'off' }
  const picked = chat({ ownWorktree: true })
  expect(await startNewChat(picked)).toMatchObject({ worktree: made })
  // Stopped, and picked again the other way.
  expect(await startNewChat({ ...picked, ownWorktree: false })).toEqual(plain)
})

it('says so when a picked worktree can not be made of a plain folder', async () => {
  create = () =>
    Promise.reject({ code: 'S223', message: '/w is not in a git repository' })
  expect((await startNewChat(chat({ ownWorktree: true })))?.notice).toMatch(
    /without a worktree: \/w is not in a git repository\.$/,
  )
})

/** What Stop does with a worktree on its way. The worker's answers are its own:
    `create` ends with S225 when the cancel came in time, else as it would. */
const go: UserMessage = { id: 'm', role: 'user', content: 'Go', createdAt: 1 }
const cancels = () => mocks.call.mock.calls.filter(([id]) => id === CANCEL)
const failed = (code: string, message: string) =>
  Object.assign(new Error(message), { code })
/** A start that has asked the worker, with a way to let `create` answer. */
async function onItsWay(chat: Parameters<typeof startNewChat>[0]) {
  let answer = (_: unknown) => {}
  let fail = (_: unknown) => {}
  create = () =>
    new Promise((resolve, reject) => {
      answer = resolve
      fail = reject
    })
  const before = created().length
  const begun = beginChatStart(chat.id, go)
  const start = startNewChat(chat)
  start.catch(() => undefined)
  await vi.waitFor(() => expect(created()).toHaveLength(before + 1))
  return {
    start,
    done: () => answer(made),
    fail: (error: unknown) => fail(error),
    stop: () => {
      stopChatStart(chat.id)
      begun?.end()
    },
  }
}

it('has a worktree taken back that is still being made, and makes another', async () => {
  mocks.functions.push(CANCEL)
  const first = chat()
  const one = await onItsWay(first)
  const { setup, ...asked } = created()[0][1] as { setup: string }
  // Never a branch: a folder somebody else could ask for as well.
  expect(asked).toEqual({ path: '/w/acme/web', from_remote: true })
  one.stop()
  await vi.waitFor(() => expect(cancels()).toHaveLength(1))
  expect(cancels()[0][1]).toEqual({ id: setup })
  // Sent again at once: not before it is said what became of the first.
  beginChatStart(first.id, go)
  const left = whatStopLeft(first.id)
  const again = startNewChat(first)
  await new Promise((resolve) => setTimeout(resolve, 20))
  expect(created()).toHaveLength(1)
  one.fail(failed('S225', 'it was cancelled'))
  create = async () => made
  expect(await again).toMatchObject({ worktree: made })
  expect(await left).toBeNull()
  expect(created()).toHaveLength(2)
  expect((created()[1][1] as { setup: string }).setup).not.toBe(setup)
  expect(cancels()).toHaveLength(1)
})

it('takes one that was done in the moment of the Stop', async () => {
  mocks.functions.push(CANCEL)
  const first = chat()
  const one = await onItsWay(first)
  one.stop()
  one.done()
  expect(await whatStopLeft(first.id)).toBeNull()
  expect(await startNewChat(first)).toMatchObject({ worktree: made })
  expect(created()).toHaveLength(1)
})

it('never takes back one that was handed out, sent or not', async () => {
  mocks.functions.push(CANCEL)
  const first = chat()
  const one = await onItsWay(first)
  one.done()
  await one.start
  one.stop()
  chatStarted(first.id)
  // What deleting a chat does.
  stopChatStart(first.id)
  await new Promise((resolve) => setTimeout(resolve, 20))
  expect(cancels()).toHaveLength(0)
})

it('says what a Stop left on the disk, and takes none of it', async () => {
  mocks.functions.push(CANCEL)
  const first = chat()
  const one = await onItsWay(first)
  one.stop()
  const left = whatStopLeft(first.id)
  one.fail(failed('S226', '/w/acme.chat-1 could not be removed'))
  expect(await left).toContain('could not be removed')
  create = async () => made
  expect(await startNewChat(first)).toMatchObject({ worktree: made })
  expect(created()).toHaveLength(2)
})

it.each([
  ['is refused', () => Promise.reject(new Error('gone'))],
  ['is never answered', () => new Promise(() => {})],
])('goes by the call itself when the cancel %s', async (_, cancel) => {
  mocks.functions.push(CANCEL)
  const answer = mocks.call.getMockImplementation()
  mocks.call.mockImplementation(async (id, payload) =>
    id === CANCEL ? cancel() : answer?.(id, payload),
  )
  const first = chat()
  const one = await onItsWay(first)
  one.stop()
  const again = startNewChat(first)
  await new Promise((resolve) => setTimeout(resolve, 20))
  expect(created()).toHaveLength(1)
  one.done()
  expect(await again).toMatchObject({ worktree: made })
  expect(created()).toHaveLength(1)
})

it('makes no second one unsaid when the call itself gets no answer', async () => {
  mocks.functions.push(CANCEL)
  const first = chat()
  const one = await onItsWay(first)
  one.stop()
  const left = whatStopLeft(first.id)
  const again = startNewChat(first)
  // It waits for the first one by now.
  await new Promise((resolve) => setTimeout(resolve, 20))
  one.fail(failed('TIMEOUT', 'the connection was lost'))
  await expect(again).rejects.toThrow('the connection was lost')
  // Said also when nobody had sent again yet.
  expect(await left).toContain('the connection was lost')
  expect(created()).toHaveLength(1)
  create = async () => made
  expect(await startNewChat(first)).toMatchObject({ worktree: made })
  expect(created()).toHaveLength(2)
})

it('asks an IDE worker without a cancel for nothing new', async () => {
  const first = chat()
  const one = await onItsWay(first)
  expect(created()[0][1]).toEqual({ path: '/w/acme/web', from_remote: true })
  one.stop()
  one.done()
  expect(await startNewChat(first)).toMatchObject({ worktree: made })
  expect(cancels()).toHaveLength(0)
  expect(created()).toHaveLength(1)
})

it('makes none when it is stopped before the worker was asked', async () => {
  mocks.functions.push(CANCEL)
  let list = (_: unknown) => {}
  const answer = mocks.call.getMockImplementation()
  mocks.call.mockImplementation(async (id, payload) => {
    if (id === 'harness::projects::list')
      await new Promise((resolve) => (list = resolve))
    return answer?.(id, payload)
  })
  const first = chat()
  const begun = beginChatStart(first.id, go)
  const start = startNewChat(first)
  start.catch(() => undefined)
  await vi.waitFor(() =>
    expect(mocks.call.mock.calls.map(([id]) => id)).toContain(
      'harness::projects::list',
    ),
  )
  stopChatStart(first.id)
  begun?.end()
  list(null)
  await expect(start).rejects.toThrow()
  expect(created()).toHaveLength(0)
  expect(cancels()).toHaveLength(0)
})
