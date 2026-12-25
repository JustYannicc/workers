// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import {
  resetChatSettingsForTests,
  seedChatSettingsForTests,
} from '@/hooks/use-chat-settings'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'

const mocks = vi.hoisted(() => ({
  status: '',
  create: vi.fn<(payload: unknown) => Promise<unknown>>(),
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    browserId: 'tab',
    call: async (id: string, payload: { args?: string[] }) => {
      if (id === 'shell::worktree::create') return mocks.create(payload)
      if (id === 'shell::exec')
        return {
          exit_code: 0,
          stderr: '',
          stdout: payload.args?.includes('status') ? mocks.status : 'c0ffee\n',
        }
      throw new Error('no engine in tests')
    },
    on: () => () => {},
    observe: () => () => {},
  }),
}))

import { useMoveToWorktree } from './use-move-to-worktree'

const made = { path: '/w/acme.chat-1', folder: '/w/acme.chat-1/web', note: 'n' }
const onMoved = vi.fn()
const onFailed = vi.fn()
let move: (() => void) | undefined
let root: Root
let host: HTMLDivElement

function Probe({ dir }: { dir: string }) {
  const mover = useMoveToWorktree({ dir, enabled: true, onMoved, onFailed })
  move = mover.move
  return mover.dialog
}
const show = (dir = '/w/acme/web') =>
  act(async () => root.render(<Probe dir={dir} />))
const button = (label: string) =>
  [...document.querySelectorAll('button')].find((b) => b.textContent === label)

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.clearAllMocks()
  mocks.status = ''
  mocks.create.mockResolvedValue(made)
  setChatCapabilitiesForTests({ chatSettings: true, worktrees: true })
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
  await show()
  await act(async () =>
    seedChatSettingsForTests({
      descriptions: { agent_writes: true },
      worktrees: { new_chats: false, from_remote: true },
    }),
  )
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  resetChatSettingsForTests()
  setChatCapabilitiesForTests(null)
  vi.unstubAllGlobals()
})

it('is not offered on a harness or an IDE worker without worktrees', async () => {
  await act(async () => setChatCapabilitiesForTests({ chatSettings: true }))
  expect(move).toBeUndefined()
  await act(async () =>
    setChatCapabilitiesForTests({ chatSettings: true, worktrees: true }),
  )
  expect(move).toBeDefined()
  await act(async () =>
    seedChatSettingsForTests({ descriptions: { agent_writes: true } }),
  )
  expect(move).toBeUndefined()
})

it("starts from the commit the chat's folder is at, not from the remote", async () => {
  await act(async () => move?.())
  expect(mocks.create).toHaveBeenCalledWith({
    path: '/w/acme/web',
    base: 'c0ffee',
    from_remote: false,
  })
  expect(onMoved).toHaveBeenCalledWith(made, '/w/acme/web')
})

it('asks before it leaves changes behind, and makes nothing on a no', async () => {
  mocks.status = ' M a.ts\n?? b.ts\n'
  await act(async () => move?.())
  expect(document.body.textContent).toContain('2 files have changes')
  await act(async () => button('Cancel')?.click())
  expect(mocks.create).not.toHaveBeenCalled()
  await act(async () => move?.())
  await act(async () => button('Move')?.click())
  expect(onMoved).toHaveBeenCalledOnce()
})

it('leaves a chat where it is when it fails or has moved meanwhile', async () => {
  mocks.create.mockRejectedValueOnce(new Error('disk full'))
  await act(async () => move?.())
  expect(onFailed.mock.lastCall?.[0]).toContain('disk full')
  let ready = (_: unknown) => {}
  mocks.create.mockReturnValueOnce(
    new Promise((resolve) => {
      ready = resolve
    }),
  )
  await act(async () => move?.())
  await show('/w/other')
  await act(async () => ready(made))
  expect(onFailed.mock.lastCall?.[0]).toContain('/w/acme.chat-1')
  expect(onMoved).not.toHaveBeenCalled()
})
