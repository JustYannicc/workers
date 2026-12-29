// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { ChatProject } from '@/lib/backend/projects'
import type { MoveDeps } from '@/lib/move-to-worktree'

const mocks = vi.hoisted(() => ({
  move: vi.fn<(id: string, deps: MoveDeps) => Promise<void>>(),
  setUp: vi.fn(async () => {}),
  sync: vi.fn(async () => {}),
}))
vi.mock('@/lib/move-to-worktree', () => ({ moveToWorktree: mocks.move }))
vi.mock('@/lib/setup-script', () => ({ setUpWorktree: mocks.setUp }))
vi.mock('@/lib/editor-sync', () => ({ syncEditorWorkspace: mocks.sync }))

import { MoveChatHost, type MoveChatHostProps } from './MoveChatHost'
import { requestMoveChat } from './move-chat-request'

const made = {
  path: '/w/acme.chat-1',
  folder: '/w/acme.chat-1/web',
  branch: 'chat-1',
  note: 'the remote could not be reached',
}
const acme = { id: 'p', name: 'Acme', folders: ['/w/acme'] } as ChatProject
const props = {
  chats: [{ id: 'c', title: 'Checkout', workingDir: '/w/acme/web' }],
  projects: [acme],
  shownId: 'c' as string | null,
  setWorkingDir: vi.fn(),
  moveToProject: vi.fn(async () => {}),
  appendMessage: vi.fn(),
}
const said = () =>
  props.appendMessage.mock.calls.map(([, message]) => message.content)
let root: Root
let host: HTMLDivElement
const show = (over: Partial<MoveChatHostProps> = {}) =>
  act(async () => root.render(<MoveChatHost {...props} {...over} />))
/** The person picks it in the menu: what the move was given. */
async function ask(): Promise<MoveDeps> {
  await act(async () => requestMoveChat('c'))
  return mocks.move.mock.lastCall?.[1] as MoveDeps
}

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.clearAllMocks()
  mocks.move.mockResolvedValue()
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
  await show()
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  vi.unstubAllGlobals()
})

it('gives the chat its folder, its project and its setup script', async () => {
  const deps = await ask()
  await act(async () => deps.apply(made, '/w/acme/web', acme))
  expect(props.setWorkingDir).toHaveBeenCalledWith('c', made.folder, {
    keep: true,
    remember: false,
  })
  expect(props.moveToProject).toHaveBeenCalledWith('c', 'p')
  expect(said()[1]).toBe('the remote could not be reached')
  expect(mocks.sync).toHaveBeenCalledWith(made.folder)
  expect(mocks.setUp).toHaveBeenCalledWith('c', {
    ...made,
    origin: { dir: '/w/acme/web', project: acme },
  })
})

it('goes by the chat as it is by then', async () => {
  const deps = await ask()
  const elsewhere = {
    id: 'c',
    title: 'Checkout',
    workingDir: '/w/acme/web',
    projectId: 'x',
  }
  await show({ chats: [elsewhere], projects: null, shownId: 'other' })
  expect(deps.chat()).toBe(elsewhere)
  expect(deps.projects()).toBeNull()
  await act(async () => deps.apply(made, '/w/acme/web', acme))
  expect(props.moveToProject).not.toHaveBeenCalled()
  expect(mocks.sync).not.toHaveBeenCalled()
  // Nothing is known of a chat once its pane is closed.
  await act(async () => root.render(null))
  expect(deps.chat()).toBeUndefined()
})

it('says so when the project could not be kept', async () => {
  props.moveToProject.mockRejectedValueOnce(new Error('offline'))
  const deps = await ask()
  await act(async () => deps.apply(made, '/w/acme/web', acme))
  expect(said().at(-1)).toContain('could not be put into Acme: offline')
})

it('runs in the pane that has the chat open, not the one opened last', async () => {
  const right = document.createElement('div')
  const other = createRoot(right)
  await act(async () =>
    other.render(<MoveChatHost {...props} chats={[]} shownId="d" />),
  )
  const deps = await ask()
  expect(mocks.move).toHaveBeenCalledOnce()
  await act(async () => other.unmount())
  expect(deps.chat()?.id).toBe('c')
})

it('asks in a dialog of its own', async () => {
  const deps = await ask()
  let yes: Promise<boolean> | undefined
  await act(async () => {
    yes = deps.ask('Two files stay.')
  })
  expect(document.body.textContent).toContain('Two files stay.')
  expect(document.body.textContent).toContain('Move “Checkout” without')
  await act(async () =>
    [...document.querySelectorAll('button')]
      .find((button) => button.textContent === 'Move')
      ?.click(),
  )
  expect(await yes).toBe(true)
})
