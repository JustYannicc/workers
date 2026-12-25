// @vitest-environment jsdom

import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { PublishNext, PublishStatus } from '@/lib/backend/publish'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import { resetFoldedGroups } from '@/lib/context-groups'
import type { Conversation } from '@/types/chat'
;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

/** A made-up ide worker: no git runs and nothing is ever pushed. */
const ide = vi.hoisted(() => ({
  next: null as unknown,
  status: null as unknown,
  refuse: null as unknown,
  pull: { exit_code: 0, stdout: '', stderr: '' },
  calls: [] as [string, Record<string, unknown>][],
  observed: [] as { fn: string; args: unknown; target: string }[],
  handlers: new Map<string, (payload: unknown) => void>(),
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    browserId: 'tab',
    call: async (fn: string, payload: Record<string, unknown>) => {
      const args = (payload.args ?? []) as string[]
      if (fn === 'shell::exec' && args[0] !== 'pull') {
        return {
          exit_code: 0,
          stdout: args.includes('status')
            ? '## feat/x...origin/feat/x\n M a.ts\n M b.ts\n'
            : args.includes('remote')
              ? 'git@github.com:o/r.git\n'
              : '',
        }
      }
      ide.calls.push([fn, payload])
      if (fn === 'shell::exec') return ide.pull
      if (fn === 'shell::scm::next') {
        if (!ide.next) throw new Error('not_a_repository')
        return ide.next
      }
      if (fn === 'shell::scm::publish') {
        if (ide.refuse) throw ide.refuse
        return { id: 'pub_1' }
      }
      if (fn === 'shell::scm::publish-status') return ide.status
      return { items: [] }
    },
    on: (id: string, handler: (payload: unknown) => void) => {
      ide.handlers.set(id, handler)
      return () => ide.handlers.delete(id)
    },
    observe: (
      { function_id: fn, args }: { function_id: string; args?: unknown },
      target: string,
    ) => {
      const entry = { fn, args, target }
      ide.observed.push(entry)
      return () => ide.observed.splice(ide.observed.indexOf(entry), 1)
    },
  }),
}))
const media = vi.hoisted(() => ({ noHover: false }))
vi.mock('@/hooks/use-media-query', async (original) => ({
  ...(await original<object>()),
  useMediaQuery: (query: string) =>
    query === '(hover: none)' ? media.noHover : false,
}))

import { ChatContextPanel } from './ChatContextPanel'

const ADDRESS = 'git@github.com:o/r.git'
const next = (over: Partial<PublishNext> = {}): PublishNext => ({
  root: '/work/repo',
  branch: 'feat/x',
  head: 'c0ffee1',
  default_branch: 'main',
  remote: {
    name: 'origin',
    address: ADDRESS,
    host: 'github.com',
    scope: 'o/r',
  },
  opens_into: { scope: 'o/r', branch: 'main' },
  ahead: 0,
  behind: 0,
  changes: {
    count: 2,
    files: ['a.ts', 'b.ts'],
    added: 5,
    removed: 1,
    fingerprint: 'fp-1',
  },
  next: 'commit_push_open',
  stops: [],
  ...over,
})
const run = (over: Partial<PublishStatus> = {}): PublishStatus => ({
  id: 'pub_1',
  path: '/work/repo',
  branch: 'feat/x',
  state: 'running',
  step: 'check',
  session_id: 'main',
  started_at_ms: Date.now(),
  ...over,
})
const COMMIT = { id: 'abc1234def', subject: 'Fix it' }
const PUSHED = {
  remote: 'origin',
  address: ADDRESS,
  branch: 'feat/x',
  commit: COMMIT.id,
}
const PR = {
  number: 12,
  url: 'https://github.com/o/r/pull/12',
  title: 'Fix it',
  state: 'open',
}

const ask = vi.fn()
let root: Root | null = null
let view: HTMLElement
const settle = () =>
  act(async () => {
    for (let i = 0; i < 5; i += 1)
      await new Promise((resolve) => setTimeout(resolve, 0))
  })
const chat = (id: string, over: Partial<Conversation> = {}): Conversation => ({
  id,
  title: id,
  model: null,
  messages: [],
  createdAt: 1,
  updatedAt: 1,
  ...over,
})

async function render({
  over = {} as Partial<Conversation>,
  others = [] as Conversation[],
  active = true,
  publish = true,
} = {}) {
  await act(async () => setChatCapabilitiesForTests({ publish, links: true }))
  if (!root) {
    view = document.body.appendChild(document.createElement('div'))
    root = createRoot(view)
  }
  const conversation = chat('main', {
    model: 'openai::one',
    workingDir: '/work/repo',
    ...over,
  })
  await act(async () =>
    root?.render(
      <TooltipProvider delay={0}>
        <ChatContextPanel
          conversation={conversation}
          conversations={[conversation, ...others]}
          connectionState="connected"
          observers={[]}
          onDisposeObserver={() => {}}
          onOpenConversation={() => {}}
          shellAvailable
          githubAvailable={false}
          active={active}
          onAskAgent={ask}
        />
      </TooltipProvider>,
    ),
  )
  await settle()
}

const project = () =>
  view.querySelector<HTMLElement>('section[aria-label="Project"]')
const text = () => project()?.textContent ?? ''
const dialog = () => document.querySelector<HTMLElement>('[role="dialog"]')
const button = (name: string, within: ParentNode = document) =>
  [...within.querySelectorAll('button')].find(
    (el) => (el.getAttribute('aria-label') ?? el.textContent)?.trim() === name,
  )
const press = async (name: string, within?: ParentNode) => {
  const target = button(name, within)
  expect(target, name).toBeDefined()
  await act(async () => target?.click())
  await settle()
}
const inDialog = (name: string) => press(name, dialog() ?? undefined)
/** A tick or a choice of the dialog, by the words beside it. */
const choose = async (words: string) => {
  const label = [...(dialog()?.querySelectorAll('label, span') ?? [])].find(
    (el) => el.textContent?.trim() === words,
  ) as HTMLElement | undefined
  expect(label, words).toBeDefined()
  await act(async () => (label?.closest('label') ?? label)?.click())
}
const type = async (label: string, value: string) => {
  const id = [...(dialog()?.querySelectorAll('label') ?? [])].find(
    (el) => el.textContent === label,
  )?.htmlFor
  const input = document.getElementById(id ?? '') as HTMLTextAreaElement
  const proto = Object.getPrototypeOf(input)
  await act(async () => {
    Object.getOwnPropertyDescriptor(proto, 'value')?.set?.call(input, value)
    input.dispatchEvent(new Event('input', { bubbles: true }))
  })
}
const field = (label: string) => {
  const id = [...(dialog()?.querySelectorAll('label') ?? [])].find(
    (el) => el.textContent === label,
  )?.htmlFor
  return (document.getElementById(id ?? '') as HTMLTextAreaElement | null)
    ?.value
}
const called = (fn: string) =>
  ide.calls.filter(([id]) => id === fn).map(([, payload]) => payload)
const published = () => called('shell::scm::publish')
/** The worker says that a run got further. */
const status = async (now: PublishStatus | null) => {
  ide.status = now
  const target = ide.observed.find(
    ({ fn }) => fn === 'shell::scm::on-publish-changed',
  )?.target
  expect(target).toBeDefined()
  await act(async () =>
    ide.handlers.get(target?.replace(/::tab$/, '') ?? '')?.({
      id: 'pub_1',
      path: '/work/repo',
    }),
  )
  await settle()
}
const LABEL = 'Commit, push & open PR'

beforeEach(() => {
  window.localStorage.clear()
  window.sessionStorage.clear()
  resetFoldedGroups()
  ask.mockReset()
  media.noHover = false
  Object.assign(ide, {
    next: next(),
    status: null,
    refuse: null,
    pull: { exit_code: 0, stdout: '', stderr: '' },
    calls: [],
    observed: [],
  })
  ide.handlers.clear()
})
afterEach(() => {
  act(() => root?.unmount())
  root = null
  document.body.innerHTML = ''
  setChatCapabilitiesForTests(null)
  vi.useRealTimers()
})

describe('the button for what is left', () => {
  it.each([
    ['commit_push_open', LABEL],
    ['commit_push', 'Commit & push'],
    ['commit', 'Commit'],
    ['push_open', 'Push & open PR'],
    ['push', 'Push'],
    ['open', 'Open PR'],
    ['pull', 'Pull'],
  ] as const)('%s reads "%s"', async (word, label) => {
    ide.next = next({ next: word })
    await render()
    expect(button(label)).toBeDefined()
    expect(text()).not.toContain('Create pull request')
  })

  it('is not there when nothing is left, or outside a checkout', async () => {
    ide.next = next({ next: 'none' })
    await render()
    expect(button('More ways to do it')).toBeUndefined()
    act(() => root?.unmount())
    root = null
    ide.next = null
    await render()
    expect(button('More ways to do it')).toBeUndefined()
  })

  it('leaves everything as it was with an older worker', async () => {
    await render({ publish: false })
    expect(ide.calls.filter(([fn]) => fn.startsWith('shell::scm'))).toEqual([])
    expect(button(LABEL)).toBeUndefined()
  })

  it('stays hidden for somebody who hid the old prompt, and reads nothing', async () => {
    window.localStorage.setItem('iii-context-hidden', '["project:create-pr"]')
    await render()
    expect(button(LABEL)).toBeUndefined()
    expect(called('shell::scm::next')).toEqual([])
  })

  it('says branch, address, files and target, and sends exactly that', async () => {
    await render()
    const about = button(LABEL)?.getAttribute('aria-describedby') ?? ''
    expect(document.getElementById(about)?.textContent).toBe(
      `Commits 2 files on feat/x. Pushes it to ${ADDRESS}. Opens a pull request into main of o/r.`,
    )
    await press(LABEL)
    expect(dialog()).toBeNull()
    expect(published()).toEqual([
      {
        path: '/work/repo',
        seen: {
          branch: 'feat/x',
          head: 'c0ffee1',
          fingerprint: 'fp-1',
          address: ADDRESS,
          // The yes is for this repository as well.
          opens_into: { scope: 'o/r', branch: 'main' },
        },
        steps: ['commit', 'push', 'open'],
        session_id: 'main',
        fallback_model: 'openai::one',
      },
    ])
  })

  it('shows the same in a dialog first where nothing hovers', async () => {
    media.noHover = true
    await render()
    await press(LABEL)
    expect(published()).toEqual([])
    expect(dialog()?.textContent).toContain(`Pushes it to ${ADDRESS}.`)
    await inDialog(LABEL)
    expect(published()).toHaveLength(1)
  })

  it.each([
    ['the chat itself', { over: { status: 'working' } }],
    [
      'a sub-agent',
      { others: [chat('sub', { parentId: 'main', status: 'working' })] },
    ],
    [
      'another chat in the folder',
      {
        others: [chat('b', { workingDir: '/work/repo', status: 'working' })],
      },
    ],
  ] as const)('waits while %s works there', async (_, options) => {
    await render(options as Parameters<typeof render>[0])
    const about = button(LABEL)?.getAttribute('aria-describedby') ?? ''
    expect(document.getElementById(about)?.textContent).toBe(
      'The agent is still working here.',
    )
    await press(LABEL)
    expect(published()).toEqual([])
  })

  it('cannot be confirmed any more once the agent begins to work', async () => {
    media.noHover = true
    await render()
    await press(LABEL)
    await render({ over: { status: 'working' } })
    expect(dialog()?.textContent).toContain('still working here')
    expect(button(LABEL, dialog() ?? undefined)?.disabled).toBe(true)
  })

  it('reads again after a turn, on focus and when git changed, never by itself', async () => {
    const reads = () => called('shell::scm::next').length
    await render()
    expect(reads()).toBe(1)
    await render({ over: { status: 'working' } })
    expect(reads()).toBe(1)
    await render({ over: { status: 'done' } })
    expect(reads()).toBe(2)
    await act(async () => void window.dispatchEvent(new Event('focus')))
    await settle()
    expect(reads()).toBe(3)
    const target = ide.observed
      .filter(({ fn }) => fn === 'shell::on-git-changed')
      .map((entry) => ide.handlers.get(entry.target.replace(/::tab$/, '')))
    await act(async () => {
      for (const handler of target) handler?.({})
    })
    await settle()
    expect(reads()).toBe(4)
    await render({ active: false })
    expect(
      ide.observed.filter(({ fn }) => fn.startsWith('shell::scm')),
    ).toEqual([])
  })
})

describe('what is asked beforehand', () => {
  const onMain = {
    code: 'default_branch',
    message: 'main is the default branch.',
  }

  it('offers a new branch first when it is the main one', async () => {
    ide.next = next({
      branch: 'main',
      next: 'commit_push',
      stops: [
        onMain,
        { code: 'others_commits', message: 'main has commits by Ada.' },
      ],
      new_branch_address: 'git@github.com:me/r.git',
      new_branch_opens_into: { scope: 'up/r', branch: 'dev' },
    })
    await render()
    await press('Commit & push')
    expect(published()).toEqual([])
    // Somebody else's commits are on main, not on a new branch.
    expect(dialog()?.textContent).not.toContain('Ada')
    expect(dialog()?.textContent).toContain('to git@github.com:me/r.git')
    expect(dialog()?.textContent).toContain('into dev of up/r')
    await inDialog(LABEL)
    expect(published()[0]).toMatchObject({
      new_branch: '',
      steps: ['commit', 'push', 'open'],
      seen: {
        branch: 'main',
        address: 'git@github.com:me/r.git',
        opens_into: { scope: 'up/r', branch: 'dev' },
      },
    })
    expect(published()[0]?.allow).toBeUndefined()
  })

  it('takes the main branch only with a yes to each thing', async () => {
    ide.next = next({
      branch: 'main',
      next: 'commit_push',
      stops: [
        onMain,
        { code: 'others_commits', message: 'main has commits by Ada.' },
      ],
    })
    await render()
    await press('Commit & push')
    await choose('Commit and push to main')
    expect(button('Commit & push', dialog() ?? undefined)?.disabled).toBe(true)
    await choose('Push on top of them')
    await inDialog('Commit & push')
    expect(published()[0]).toMatchObject({
      seen: { address: ADDRESS },
      allow: ['others_commits', 'default_branch'],
    })
    expect(published()[0]?.new_branch).toBeUndefined()
    // Nothing is opened, whatever has become of a pull request by then.
    expect(published()[0]?.steps).toEqual(['commit', 'push'])
    expect(published()[0]?.seen).not.toHaveProperty('opens_into.scope')
  })

  it('names what a hook put into the commit, and pushes it only after a yes', async () => {
    const stop = {
      code: 'unexpected_files',
      message: 'What would be pushed has files in it that nobody chose: .env.',
      files: ['.env'],
    }
    ide.next = next({ next: 'push_open', ahead: 1, stops: [stop] })
    await render()
    await press('Push & open PR')
    expect(published()).toEqual([])
    expect(dialog()?.querySelector('li')?.textContent).toBe('.env')
    expect(button('Push & open PR', dialog() ?? undefined)?.disabled).toBe(true)
    await choose('Push them all the same')
    await inDialog('Push & open PR')
    expect(published()[0]).toMatchObject({
      steps: ['push', 'open'],
      allow: ['unexpected_files'],
    })
  })

  it('no longer asks once those files are out of the commit', async () => {
    ide.next = next({ next: 'push_open', ahead: 1 })
    ide.status = run({
      state: 'stopped',
      stop: {
        code: 'unexpected_files',
        message: 'It holds .env',
        files: ['.env'],
      },
    })
    await render()
    await press('Push & open PR')
    expect(dialog()).toBeNull()
    expect(published()[0]?.allow).toBeUndefined()
  })

  const secret = next({
    changes: { ...next().changes, count: 3, files: ['.env', 'a.ts', 'b.ts'] },
    stops: [
      {
        code: 'sensitive_files',
        message: '.env looks like a secret.',
        files: ['.env'],
      },
    ],
  })

  it('leaves out what looks like a secret, unless told otherwise', async () => {
    ide.next = secret
    await render()
    await press(LABEL)
    expect(dialog()?.textContent).toContain('.env looks like a secret.')
    expect(dialog()?.textContent).toContain('Commits 2 files')
    await inDialog(LABEL)
    expect(published()[0]).toMatchObject({ files: ['a.ts', 'b.ts'] })
    expect(published()[0]?.allow).toBeUndefined()
    // The yes of one click is none for the next.
    ide.status = null
    await press(LABEL)
    await choose('Commit them too')
    await inDialog(LABEL)
    expect(published()[1]?.allow).toEqual(['sensitive_files'])
    expect(published()[1]?.files).toBeUndefined()
    await press(LABEL)
    expect(dialog()?.textContent).toContain('Commits 2 files')
  })

  it('needs a yes when nothing but a secret changed', async () => {
    ide.next = {
      ...secret,
      changes: { ...secret.changes, count: 1, files: ['.env'] },
    }
    await render()
    await press(LABEL)
    expect(button(LABEL, dialog() ?? undefined)?.disabled).toBe(true)
    await choose('Commit them anyway')
    await inDialog(LABEL)
    expect(published()[0]).toMatchObject({ allow: ['sensitive_files'] })
  })

  it('names an address nobody pushed to, also one only the last run knew', async () => {
    ide.status = run({
      state: 'stopped',
      ended_at_ms: 1,
      stop: {
        code: 'new_address',
        message: 'Nobody has pushed from here to it yet.',
        address: ADDRESS,
      },
    })
    await render()
    await press(LABEL)
    await choose(`Push to ${ADDRESS}`)
    await inDialog(LABEL)
    expect(published()[0]?.allow).toEqual(['new_address'])
  })
})

describe('"Commit…"', () => {
  const openIt = async () => {
    await press('More ways to do it')
    const entry = [
      ...document.querySelectorAll<HTMLElement>('[role="menuitem"]'),
    ].find((el) => el.textContent === 'Commit…')
    await act(async () => entry?.click())
    await settle()
  }

  it('sends the files and texts that were chosen, and leaves empty ones out', async () => {
    await render()
    await openIt()
    await choose('b.ts')
    await type('Commit message', 'Fix the till')
    await type('Title of the pull request', 'Till')
    await inDialog(LABEL)
    expect(published()[0]).toMatchObject({
      files: ['a.ts'],
      message: 'Fix the till',
      title: 'Till',
    })
    expect(published()[0]?.body).toBeUndefined()
  })

  it('has the texts again after it was closed, and after a run that stopped', async () => {
    await render()
    await openIt()
    await type('Commit message', 'Fix the till')
    await inDialog('Cancel')
    expect(published()).toEqual([])
    await openIt()
    expect(field('Commit message')).toBe('Fix the till')
    await inDialog(LABEL)
    await status(run())
    await status(
      run({
        state: 'failed',
        stop: { code: 'hook_failed', message: 'The hook refused.' },
      }),
    )
    await openIt()
    expect(field('Commit message')).toBe('Fix the till')
    await inDialog(LABEL)
    await status(run({ id: 'pub_2' }))
    await status(run({ id: 'pub_2', state: 'done', commit: COMMIT }))
    await openIt()
    expect(field('Commit message')).toBe('')
  })

  it('starts secrets unticked, and asks before one goes in', async () => {
    ide.next = next({
      changes: { ...next().changes, files: ['.env', 'a.ts'] },
      stops: [
        {
          code: 'sensitive_files',
          message: '.env looks like a secret.',
          files: ['.env'],
        },
      ],
    })
    await render()
    await openIt()
    expect(dialog()?.textContent).toContain('1 of 2 files')
    expect(dialog()?.textContent).not.toContain('looks like a secret.')
    const env = [...(dialog()?.querySelectorAll('label') ?? [])].find((el) =>
      el.textContent?.startsWith('.env'),
    )
    await act(async () => env?.click())
    expect(button(LABEL, dialog() ?? undefined)?.disabled).toBe(true)
    await choose('Commit them anyway')
    await inDialog(LABEL)
    expect(published()[0]?.allow).toEqual(['sensitive_files'])
  })
})

describe('a run', () => {
  it('says each step, on a page that did not start it too', async () => {
    ide.status = run({ step: 'write' })
    await render()
    expect(text()).toContain('Writing the message…')
    expect(button(LABEL)).toBeUndefined()
    for (const [step, words] of [
      ['commit', 'Committing…'],
      ['push', 'Pushing…'],
      ['open', 'Opening the pull request…'],
    ] as const) {
      await status(run({ step }))
      expect(text()).toContain(words)
    }
  })

  it('starts once, however often it is clicked', async () => {
    await render()
    const target = button(LABEL)
    await act(async () => {
      target?.click()
      target?.click()
    })
    await settle()
    expect(published()).toHaveLength(1)
  })

  it('says what was done with the link, links it to the chat, and goes', async () => {
    await render()
    await status(run())
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] })
    ide.next = next({ next: 'none' })
    ide.status = run({
      state: 'done',
      step: 'open',
      commit: COMMIT,
      pushed: PUSHED,
      open: 'created',
      pull_request: PR,
      ended_at_ms: Date.now(),
    })
    const target = ide.observed.find(
      ({ fn }) => fn === 'shell::scm::on-publish-changed',
    )?.target
    await act(async () => {
      ide.handlers.get(target?.replace(/::tab$/, '') ?? '')?.({})
      await vi.advanceTimersByTimeAsync(100)
    })
    expect(text()).toContain(
      'Committed abc1234, pushed and opened the pull request.',
    )
    expect(
      project()?.querySelector(`a[href="${PR.url}"]`)?.textContent,
    ).toContain('#12 Fix it')
    expect(called('harness::link')).toEqual([
      { session_id: 'main', items: [{ url: PR.url }], source: 'created' },
    ])
    await act(async () => void (await vi.advanceTimersByTimeAsync(10_000)))
    expect(text()).not.toContain('Committed')
  })

  it('links what was opened while the page was closed, once', async () => {
    ide.status = run({
      state: 'done',
      open: 'created',
      pull_request: PR,
      ended_at_ms: 1,
    })
    await render()
    expect(text()).not.toContain('#12')
    expect(called('harness::link')).toHaveLength(1)
    act(() => root?.unmount())
    root = null
    await render()
    expect(called('harness::link')).toHaveLength(1)
  })

  it("does not link another chat's, nor one that was there before", async () => {
    ide.status = run({
      state: 'done',
      open: 'created',
      pull_request: PR,
      session_id: 'other',
    })
    await render()
    await status(
      run({ id: 'b', state: 'done', open: 'existing', pull_request: PR }),
    )
    expect(called('harness::link')).toEqual([])
  })

  it('keeps the reason of a failure, with what was done, until it is closed', async () => {
    ide.next = next({ next: 'push_open', ahead: 1 })
    ide.status = run({
      state: 'failed',
      step: 'push',
      commit: COMMIT,
      stop: { code: 'push_failed', message: 'The remote said no.' },
      ended_at_ms: 1,
    })
    await render()
    expect(project()?.querySelector('[role="alert"]')?.textContent).toBe(
      'Committed abc1234.The remote said no.',
    )
    expect(button('Push & open PR')).toBeDefined()
    await press('Close')
    expect(text()).not.toContain('The remote said no.')
    act(() => root?.unmount())
    root = null
    await render()
    expect(text()).not.toContain('The remote said no.')
  })

  it("has a hook's last lines in a fold", async () => {
    ide.status = run({
      state: 'failed',
      stop: {
        code: 'hook_failed',
        message: 'The pre-commit hook refused.',
        output: 'lint: 3 errors',
      },
    })
    await render()
    expect(text()).not.toContain('lint: 3 errors')
    await press('What the hook said')
    expect(text()).toContain('lint: 3 errors')
  })

  it('reads again after something changed, and never sends it again itself', async () => {
    await render()
    await press(LABEL)
    await status(run())
    ide.next = next({ changes: { ...next().changes, fingerprint: 'fp-2' } })
    await status(
      run({
        state: 'stopped',
        stop: { code: 'changed_meanwhile', message: 'There is a new commit.' },
      }),
    )
    expect(text()).toContain('There is a new commit.')
    expect(text()).toContain('click once more')
    expect(published()).toHaveLength(1)
    await press(LABEL)
    expect(published()[1]).toMatchObject({ seen: { fingerprint: 'fp-2' } })
  })

  it("leads to the host's page where no worker can open it", async () => {
    const page = 'https://git.example.com/o/r/new'
    ide.next = next({ next: 'none' })
    ide.status = run({
      state: 'done',
      pushed: PUSHED,
      open: 'unsupported',
      open_at: page,
      ended_at_ms: Date.now(),
    })
    await render()
    expect(text()).toContain('Pushed feat/x.')
    expect(project()?.querySelector(`a[href="${page}"]`)).not.toBeNull()
  })

  it('says why it could not even start', async () => {
    ide.refuse = { code: 'S216', message: 'the checkout cannot be read' }
    await render()
    await press(LABEL)
    expect(text()).toContain('the checkout cannot be read')
    expect(button(LABEL)).toBeDefined()
  })
})

describe('here and there have moved apart', () => {
  it('offers the agent, and sends nothing', async () => {
    ide.next = next({
      next: 'none',
      ahead: 1,
      behind: 2,
      stops: [{ code: 'diverged', message: 'Both have something new.' }],
    })
    await render()
    expect(text()).toContain('Both have new commits.')
    await press('Ask the agent')
    expect(ask).toHaveBeenCalledExactlyOnceWith(
      expect.stringMatching(/`feat\/x`[\s\S]*Never push by force/),
      false,
    )
  })

  it('pulls only when nothing has to be merged', async () => {
    ide.next = next({ next: 'pull', behind: 2 })
    await render()
    await press('Pull')
    expect(called('shell::exec')).toEqual([
      expect.objectContaining({ command: 'git', args: ['pull', '--ff-only'] }),
    ])
    expect(published()).toEqual([])
    ide.pull = {
      exit_code: 128,
      stdout: '',
      stderr: 'fatal: Not possible to fast-forward, aborting.',
    }
    await press('Pull')
    expect(text()).toContain('Both have new commits.')
    ide.pull.stderr =
      "fatal: could not read from 'https://ada:s3cret@example.com/r.git'"
    await press('Pull')
    expect(text()).toContain('https://example.com/r.git')
    expect(text()).not.toContain('s3cret')
  })
})
