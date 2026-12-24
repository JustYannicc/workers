import { beforeEach, expect, it, vi } from 'vitest'

const git = vi.hoisted(() => ({ exit_code: 0, stdout: '' }))
const calls = vi.hoisted(() => [] as unknown[])
const refusals = vi.hoisted(() => [] as unknown[])
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    call: async (id: string, payload: unknown) => {
      calls.push([id, payload])
      if (refusals.length > 0) throw refusals.shift()
      return git
    },
  }),
}))

import {
  chatScriptPlace,
  confirmScripts,
  isConfirmed,
  parseProjectScripts,
  projectOfChat,
  projectScriptsError,
  sentProjectScripts,
  typedScripts,
  withDoneScript,
  withSetupScript,
  worktreeScriptPlace,
} from './project-scripts'

const repo = (top: string, common: string, prefix = '') => {
  git.exit_code = 0
  git.stdout = `${top}\n${common}\n${prefix}\n`
}
beforeEach(() => {
  calls.length = 0
  repo('/w/acme', '/w/acme/.git')
})

const setup = {
  id: 'setup',
  name: 'Setup',
  command: 'pnpm install',
  icon: 'configure',
  on_worktree_create: true,
  wait: true,
}
const check = {
  id: 'check',
  name: 'Check',
  command: 'pnpm test',
  on_done: true,
}

it('reads the scripts, and nothing out of anything else', () => {
  expect(parseProjectScripts([setup, { id: 'x' }, null, 'no'])).toEqual([setup])
  expect(parseProjectScripts(undefined)).toEqual([])
  expect(parseProjectScripts({ scripts: [] })).toEqual([])
})

it('has one script for new worktrees, and keeps what it does not know', () => {
  const moved = withSetupScript([setup, check], 'check', true)
  expect(moved).toEqual([
    { id: 'setup', name: 'Setup', command: 'pnpm install', icon: 'configure' },
    { ...check, on_worktree_create: true },
  ])
  expect(withSetupScript(moved, 'check', false)[1]).toEqual(check)
})

it('has one script for archived chats, beside the one for new worktrees', () => {
  const list = withDoneScript(
    [{ ...setup, on_done: true }, check],
    check.id,
    true,
  )
  expect(list).toEqual([setup, { ...check, on_done: true }])
  const { on_done: _, ...rest } = check as Record<string, unknown>
  expect(withDoneScript(list, check.id, false)).toEqual([setup, rest])
})

it('sends trimmed scripts, leaves out empty rows and names a half one', () => {
  const blank = { id: 'b', name: ' ', command: '' }
  const sent = sentProjectScripts([{ ...check, name: ' Check ' }, blank])
  expect(sent).toEqual([check])
  expect(projectScriptsError(sent)).toBeUndefined()
  expect(projectScriptsError([{ ...check, command: '' }])).toBe(
    'Each script needs a name and a command',
  )
})

it("finds a chat's project by its mark, else by its folder", () => {
  const acme = { id: 'prj_a', folders: ['/w/acme'] }
  const inWorktree = { projectId: 'prj_a', workingDir: '/w/acme.chat-1' }
  expect(projectOfChat(inWorktree, [acme])).toBe(acme)
  expect(projectOfChat({ workingDir: '/w/acme/web' }, [acme])).toBe(acme)
  const out = { projectId: 'none', workingDir: '/w/acme' }
  expect(projectOfChat(out, [acme])).toBeNull()
})

it("runs in the worktree's copy of the project's folder", async () => {
  const at = (dir: string, folders: string[]) => {
    repo('/w/acme', '/w/acme/.git', dir === '/w/acme' ? '' : 'web/src/')
    return worktreeScriptPlace(dir, '/w/acme.chat-1', { folders })
  }
  // The chat may start further down than the project does.
  expect(await at('/w/acme/web/src', ['/w/acme'])).toEqual({
    cwd: '/w/acme.chat-1',
    env: { III_PROJECT_DIR: '/w/acme', III_WORKTREE_DIR: '/w/acme.chat-1' },
  })
  // A project that is one folder of the repository.
  expect(await at('/w/acme/web/src', ['/w/acme/web/'])).toEqual({
    cwd: '/w/acme.chat-1/web',
    env: { III_PROJECT_DIR: '/w/acme/web', III_WORKTREE_DIR: '/w/acme.chat-1' },
  })
  // A project that holds several repositories: this one's checkout.
  expect((await at('/w/acme', ['/w'])).env.III_PROJECT_DIR).toBe('/w/acme')
})

it('names the main checkout for a chat that is in a worktree already', async () => {
  repo('/w/acme.chat-1', '/w/acme/.git', 'web/')
  const project = { folders: ['/w/acme/web'] }
  expect(await chatScriptPlace('/w/acme.chat-1/web', project)).toEqual({
    cwd: '/w/acme.chat-1/web',
    env: { III_PROJECT_DIR: '/w/acme/web', III_WORKTREE_DIR: '/w/acme.chat-1' },
  })
})

it('names both folders in the main checkout, and outside git', async () => {
  repo('/w/acme', '/w/acme/.git', 'web/')
  const project = { folders: ['/w/acme'] }
  expect((await chatScriptPlace('/w/acme/web', project)).env).toEqual({
    III_PROJECT_DIR: '/w/acme',
    III_WORKTREE_DIR: '/w/acme',
  })
  git.exit_code = 128
  git.stdout = ''
  expect((await chatScriptPlace('/w/acme/web', project)).env).toEqual({
    III_PROJECT_DIR: '/w/acme',
    III_WORKTREE_DIR: '/w/acme/web',
  })
  expect(calls[0]).toEqual([
    'shell::exec',
    expect.objectContaining({ command: 'git', cwd: '/w/acme/web' }),
  ])
})

it('finds the project behind a linked folder', async () => {
  repo('/private/w/acme', '/private/w/acme/.git', 'web/')
  const project = { folders: ['/w/acme/web'] }
  const place = await worktreeScriptPlace('/w/acme/web', '/wt', project)
  expect(place).toEqual({
    cwd: '/wt/web',
    env: { III_PROJECT_DIR: '/w/acme/web', III_WORKTREE_DIR: '/wt' },
  })
})

it('takes for typed what is new, or changed in its command or its time', () => {
  const renamed = { ...check, name: 'Checks' }
  const edited = { ...setup, command: 'pnpm install --offline' }
  const added = { id: 'new', name: 'New', command: 'make' }
  expect(typedScripts([setup, check], [edited, renamed, added])).toEqual([
    edited,
    added,
  ])
  const { on_done: _, ...button } = check
  expect(typedScripts([button], [check])).toEqual([check])
  // Nobody said yes to it by taking its time away.
  expect(typedScripts([check], [button])).toEqual([])
  expect(typedScripts([{ ...check, confirmed: true }], [button])).toEqual([
    button,
  ])
})

it('says yes to a command and to when it runs, for this page and the harness', async () => {
  expect(isConfirmed('p', setup)).toBe(false)
  await confirmScripts('p', [setup])
  expect(isConfirmed('p', setup)).toBe(true)
  expect(isConfirmed('p', { ...setup, name: 'Other' })).toBe(true)
  expect(isConfirmed('p', { ...setup, command: 'x' })).toBe(false)
  expect(isConfirmed('p', { ...setup, on_done: true })).toBe(false)
  expect(isConfirmed('other', setup)).toBe(false)
  expect(calls.at(-1)).toEqual([
    'harness::projects::confirm-scripts',
    {
      project_id: 'p',
      scripts: [
        { id: 'setup', command: 'pnpm install', on_worktree_create: true },
      ],
    },
  ])
})

it('sends a yes once more when it was refused, but not to an old harness', async () => {
  vi.useFakeTimers()
  refusals.push({ code: 'person_only', message: 'not yet' })
  const sent = confirmScripts('again', [check])
  await vi.advanceTimersByTimeAsync(5_000)
  await sent
  expect(calls).toHaveLength(2)
  refusals.push({ code: 'function_not_found', message: 'not found' })
  await confirmScripts('old', [check])
  expect(calls).toHaveLength(3)
  vi.useRealTimers()
})
