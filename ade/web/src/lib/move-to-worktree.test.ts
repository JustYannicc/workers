import { beforeEach, expect, it, vi } from 'vitest'

const mocks = vi.hoisted(() => ({
  git: { commit: 'c0ffee', status: '', fails: null as string | null },
  create: vi.fn<(payload: unknown) => Promise<unknown>>(),
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    call: async (id: string, payload: { args?: string[] }) => {
      if (id === 'shell::worktree::create') return mocks.create(payload)
      const { commit, status, fails } = mocks.git
      return {
        exit_code: fails ? 128 : 0,
        stderr: fails ?? '',
        stdout: payload.args?.includes('status') ? status : `${commit}\n`,
      }
    },
  }),
}))

import type { ChatProject } from '@/lib/backend/projects'
import {
  beginChatStart,
  isChatStarting,
  isMakingWorktree,
  stopChatStart,
} from '@/lib/chat-start'
import { parseHarnessCatalog, setHarnessCatalogForTests } from '@/lib/harnesses'
import { seedScriptRunsForTests } from '@/lib/script-runs'
import { whileSending } from '@/lib/sends-under-way'
import {
  type MoveDeps,
  type MovedChat,
  moveQuestion,
  moveToWorktree,
  whyNotMovable,
} from './move-to-worktree'

const made = { path: '/w/acme.chat-1', folder: '/w/acme.chat-1/web' }
const acme = { id: 'p', name: 'Acme', folders: ['/w/acme'] } as ChatProject
let chat: MovedChat | undefined
let archived = false
const told: string[] = []
const deps = {
  chat: () => chat,
  projects: vi.fn<MoveDeps['projects']>(),
  isArchived: () => archived,
  ask: vi.fn<MoveDeps['ask']>(),
  apply: vi.fn<MoveDeps['apply']>(),
  tell: (text: string) => void told.push(text),
}
const move = () => moveToWorktree('c', deps)
/** Hold the worker's answer back until the test gives it. */
function slowly() {
  let ready = () => {}
  mocks.create.mockReturnValueOnce(
    new Promise((resolve) => {
      ready = () => resolve(made)
    }),
  )
  return () => ready()
}

beforeEach(() => {
  vi.clearAllMocks()
  chat = { id: 'c', workingDir: '/w/acme/web', status: 'idle' }
  archived = false
  told.length = 0
  mocks.git = { commit: 'c0ffee', status: '', fails: null }
  mocks.create.mockResolvedValue(made)
  deps.projects.mockReturnValue([acme])
  deps.ask.mockResolvedValue(true)
  seedScriptRunsForTests([])
})

it("starts from the commit the chat's folder is at, and keeps its project", async () => {
  await move()
  expect(mocks.create).toHaveBeenCalledWith({
    path: '/w/acme/web',
    base: 'c0ffee',
    from_remote: false,
  })
  expect(deps.ask).not.toHaveBeenCalled()
  expect(deps.apply).toHaveBeenCalledWith(made, '/w/acme/web', acme)
  expect(told).toEqual([])
  expect(isChatStarting('c')).toBe(false)
})

it('asks before it leaves changes behind, and makes nothing on a no', async () => {
  mocks.git.status = ' M a.ts\n?? b/c.ts\n'
  deps.ask.mockResolvedValueOnce(false)
  await move()
  expect(deps.ask.mock.lastCall?.[0]).toContain('2 files have changes')
  expect(mocks.create).not.toHaveBeenCalled()
  await move()
  expect(deps.apply).toHaveBeenCalledOnce()
  expect(moveQuestion('?? a\n')).toContain('One file has changes')
})

it('sends nothing to the chat meanwhile, and makes one worktree only', async () => {
  const ready = slowly()
  const moving = move()
  await vi.waitFor(() => expect(isMakingWorktree('c')).toBe(true))
  expect(isChatStarting('c')).toBe(true)
  await move()
  expect(told[0]).toContain('still starting')
  ready()
  await moving
  expect(mocks.create).toHaveBeenCalledOnce()
  expect(isMakingWorktree('c')).toBe(false)
})

it.each<[string, () => void, string]>([
  [
    'works for another client',
    () => {
      chat = { ...(chat as MovedChat), status: 'working' }
    },
    'the chat is working',
  ],
  [
    'was given another folder',
    () => {
      chat = { ...(chat as MovedChat), workingDir: '/w/other' }
    },
    'another folder meanwhile',
  ],
  [
    'committed',
    () => {
      mocks.git.commit = 'beef'
    },
    'files in it changed',
  ],
  [
    'left files',
    () => {
      mocks.git.status = '?? new.ts\n'
    },
    'files in it changed',
  ],
  [
    'was archived',
    () => {
      archived = true
    },
    'archived',
  ],
  [
    'was deleted',
    () => {
      chat = undefined
    },
    'it was deleted',
  ],
  [
    'lost its projects',
    () => {
      deps.projects.mockReturnValue(null)
    },
    'projects',
  ],
])(
  'stays when it %s meanwhile, and names the worktree',
  async (_, change, why) => {
    const ready = slowly()
    const moving = move()
    await vi.waitFor(() => expect(mocks.create).toHaveBeenCalled())
    change()
    ready()
    await moving
    expect(deps.apply).not.toHaveBeenCalled()
    expect(told).toEqual([expect.stringContaining(why)])
    expect(told[0]).toContain('/w/acme.chat-1')
  },
)

it('ends the wait on Stop, and says which worktree is left', async () => {
  const ready = slowly()
  const moving = move()
  await vi.waitFor(() => expect(mocks.create).toHaveBeenCalled())
  stopChatStart('c')
  await moving
  expect(isChatStarting('c')).toBe(false)
  expect(told).toEqual(['stopped: the chat stays in its folder.'])
  ready()
  await vi.waitFor(() => expect(told[1]).toContain('/w/acme.chat-1'))
  expect(deps.apply).not.toHaveBeenCalled()
})

it('makes none after a Stop, and does not move after one either', async () => {
  // While it reads what is there.
  let moving = move()
  stopChatStart('c')
  await moving
  expect(told).toEqual(['stopped: the chat stays in its folder.'])
  expect(mocks.create).not.toHaveBeenCalled()
  // While it asks.
  mocks.git.status = '?? a\n'
  deps.ask.mockImplementationOnce(async () => {
    stopChatStart('c')
    return true
  })
  await move()
  expect(mocks.create).not.toHaveBeenCalled()
  mocks.git.status = ''
  // While it looks once more.
  deps.isArchived = () => {
    stopChatStart('c')
    return false
  }
  moving = move()
  await moving
  deps.isArchived = () => archived
  expect(deps.apply).not.toHaveBeenCalled()
  expect(told.at(-1)).toContain('you stopped it')
  expect(told.at(-1)).toContain('/w/acme.chat-1')
})

it('says in plain words why none could be made', async () => {
  mocks.create.mockRejectedValueOnce(new Error('S223: it is a submodule'))
  await move()
  expect(told).toEqual(['the chat stays in its folder: it is a submodule'])
  mocks.create.mockRejectedValueOnce(
    new Error('Invocation timeout after 660000ms: shell::worktree::create'),
  )
  await move()
  expect(told.pop()).toBe(
    'the chat stays in its folder: making the worktree took too long. It may be there all the same',
  )
  mocks.git.fails = 'fatal: not a git repository (or any parent)'
  await move()
  expect(told[1]).toContain('is in no git repository')
  mocks.git.fails = 'fatal: Needed a single revision'
  await move()
  expect(told[2]).toContain('has no commit yet')
  mocks.git.fails = null
  deps.projects.mockReturnValue(null)
  await move()
  expect(told[3]).toContain('projects are still being read')
  expect(deps.apply).not.toHaveBeenCalled()
})

it('is for an idle chat with a folder of its own', async () => {
  const why = (over: Partial<MovedChat>) =>
    whyNotMovable({ ...(chat as MovedChat), ...over }, () => false)
  expect(why({})).toBeNull()
  expect(why({ draft: true })).toContain('no folder of its own')
  expect(why({ parentId: 'a' })).toContain('no folder of its own')
  expect(why({ workingDir: null })).toContain('no folder of its own')
  expect(why({ sessionMetadata: { read_only: true } })).toContain('only reads')
  expect(why({ status: 'working' })).toContain('working')
  expect(why({ harness: 'iii' })).toBeNull()
  expect(why({ harness: 'acp-codex' })).toBeNull()
  expect(why({ harness: 'claude-code' })).toContain('folder it started in')
  const said = (capabilities: object) =>
    setHarnessCatalogForTests(
      parseHarnessCatalog({ harnesses: [{ id: 'claude-code', capabilities }] }),
    )
  said({ background: true })
  expect(why({ harness: 'claude-code' })).toContain('folder it started in')
  said({ follows_folder: true })
  expect(why({ harness: 'claude-code' })).toBeNull()
  setHarnessCatalogForTests(null)
  // A message whose files still upload has its folder already.
  let sent = () => {}
  const sending = whileSending(
    'c',
    () =>
      new Promise<void>((resolve) => {
        sent = resolve
      }),
  )
  expect(why({})).toContain('working')
  sent()
  await sending
  expect(why({})).toBeNull()
  const start = beginChatStart('c')
  expect(why({})).toContain('still starting')
  start?.end()
  seedScriptRunsForTests([
    {
      jobId: 'j',
      chatId: 'c',
      scriptId: 's',
      name: 'Setup',
      state: 'asking',
      startedAtMs: 0,
    },
  ])
  expect(why({})).toContain('a script of the project')
})
