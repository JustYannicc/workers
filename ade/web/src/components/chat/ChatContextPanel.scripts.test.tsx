// @vitest-environment jsdom

import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { Conversation } from '@/types/chat'

const engine = vi.hoisted(() => ({
  calls: [] as [string, Record<string, unknown>][],
  servers: [] as unknown[],
  output: '',
  dialog: vi.fn(),
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    browserId: 'tab',
    connection: { wsUrl: 'ws://localhost:3113/ws' },
    call: async (id: string, payload: Record<string, unknown>) => {
      engine.calls.push([id, payload])
      if (id === 'shell::servers::list')
        return { servers: engine.servers, supported: true, read_at_ms: 1 }
      if (id === 'shell::list') return { jobs: [] }
      if (id === 'shell::status')
        return {
          job: { status: 'running', started_at_ms: 1, stdout: engine.output },
        }
      return { exit_code: 1, stdout: '', items: [] }
    },
    addConnectionStateListener: () => () => {},
    on: () => () => {},
    observe: () => () => {},
  }),
}))
vi.mock('@/components/projects/project-dialog-request', () => ({
  requestProjectDialog: engine.dialog,
}))
vi.mock('@/lib/panel-context', () => ({ requestPanelOpen: vi.fn() }))

import { seedChatProjectsForTests } from '@/hooks/use-chat-projects'
import { seedChatSettingsForTests } from '@/hooks/use-chat-settings'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import { resetFoldedGroups } from '@/lib/context-groups'
import { resetRunningServersForTests } from '@/lib/running-servers'
import { type ScriptRun, seedScriptRunsForTests } from '@/lib/script-runs'
import { ChatContextPanel } from './ChatContextPanel'

const script = (id: string, extra = {}) => ({
  id,
  name: id,
  command: `pnpm ${id}`,
  confirmed: true,
  ...extra,
})
const scripts = [
  script('setup', { on_worktree_create: true }),
  script('dev'),
  script('check'),
]
const run = (extra: Partial<ScriptRun> = {}): ScriptRun => ({
  jobId: 'job-dev',
  chatId: 'main',
  scriptId: 'dev',
  name: 'dev',
  state: 'running',
  startedAtMs: Date.now() - 65_000,
  ...extra,
})

let root: Root
let view: HTMLElement
const settle = () =>
  act(async () => {
    for (let i = 0; i < 4; i += 1)
      await new Promise((resolve) => setTimeout(resolve, 0))
  })

async function render({
  list = scripts as unknown[],
  runs = [] as ScriptRun[],
} = {}) {
  await act(async () => {
    setChatCapabilitiesForTests({
      projects: true,
      servers: true,
      browser: true,
    })
    seedChatProjectsForTests([
      {
        id: 'prj',
        name: 'web',
        color: 'blue',
        folders: ['/work'],
        created_at_ms: 0,
        updated_at_ms: 0,
        scripts: list,
      },
    ] as Parameters<typeof seedChatProjectsForTests>[0])
    seedScriptRunsForTests(runs)
  })
  const conversation: Conversation = {
    id: 'main',
    title: 'main',
    model: null,
    messages: [],
    createdAt: 1,
    updatedAt: 1,
    workingDir: '/work/web',
  }
  await act(async () =>
    root.render(
      <TooltipProvider delay={0}>
        <ChatContextPanel
          conversation={conversation}
          conversations={[conversation]}
          connectionState="connected"
          observers={[]}
          onDisposeObserver={() => {}}
          onOpenConversation={() => {}}
          shellAvailable
          githubAvailable={false}
        />
      </TooltipProvider>,
    ),
  )
  await settle()
}

const button = (name: string) =>
  [...view.querySelectorAll('button')].find(
    (el) => (el.getAttribute('aria-label') ?? el.textContent)?.trim() === name,
  )
const click = async (name: string) => {
  const target = button(name)
  expect(target, name).toBeDefined()
  await act(async () => target?.click())
  await settle()
}
const started = () =>
  engine.calls
    .filter(([id]) => id === 'shell::exec_bg')
    .map(([, payload]) => (payload.args as string[]).at(-1))

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  window.localStorage.clear()
  resetFoldedGroups()
  resetRunningServersForTests()
  engine.calls = []
  engine.servers = []
  engine.output = ''
  engine.dialog.mockReset()
  view = document.body.appendChild(document.createElement('div'))
  root = createRoot(view)
})

afterEach(async () => {
  await act(async () => root.unmount())
  document.body.innerHTML = ''
  seedChatProjectsForTests(null)
  seedScriptRunsForTests([])
  seedChatSettingsForTests(null)
  setChatCapabilitiesForTests(null)
  vi.unstubAllGlobals()
})

it('runs the main script with one click, and never twice', async () => {
  await render()
  // Not the one that runs by itself in a new worktree.
  await click('Run dev')
  expect(started()).toEqual(['pnpm dev'])
  expect(button('Run dev')).toBeUndefined()
  await click('dev is running')
  expect(started()).toHaveLength(1)
  expect(view.textContent).toContain('dev is running0:0')
  expect(button('Stop dev')).toBeDefined()
})

it('offers the others behind the arrow; the one run last comes first', async () => {
  await render()
  await act(async () => {
    button('All scripts')?.dispatchEvent(
      new MouseEvent('mousedown', { bubbles: true, button: 0 }),
    )
    button('All scripts')?.click()
  })
  const items = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')]
  expect(items.map((item) => item.textContent)).toEqual([
    'setup',
    'dev',
    'check',
    'Edit scripts',
  ])
  await act(async () => items[2]?.click())
  await settle()
  expect(started()).toEqual(['pnpm check'])
  await act(async () => seedScriptRunsForTests([]))
  expect(button('Run check')).toBeDefined()
})

it('opens the project to add the first script', async () => {
  seedChatSettingsForTests({
    descriptions: { agent_writes: true },
    worktrees: { new_chats: false },
  } as Parameters<typeof seedChatSettingsForTests>[0])
  await render({ list: [] })
  await click('Add a script')
  expect(engine.dialog).toHaveBeenCalledWith({
    mode: 'edit',
    projectId: 'prj',
  })
})

it('offers no first script where the harness keeps none', async () => {
  await render({ list: [] })
  expect(view.textContent).not.toContain('Add a script')
})

it('shows a command nobody allowed, and runs it only after a yes', async () => {
  await render({ list: [script('dev', { confirmed: false })] })
  await click('Run dev')
  expect(started()).toEqual([])
  expect(view.querySelector('[data-script-command]')?.textContent).toBe(
    'pnpm dev',
  )
  await click('dev waits for you')
  expect(started()).toEqual([])
  await click('Run')
  expect(started()).toEqual(['pnpm dev'])
})

it("has the port of the script's server on its row, not in a second one", async () => {
  const server = {
    id: 's-1',
    port: 5173,
    host: '127.0.0.1',
    url: 'http://localhost:5173',
    name: 'vite',
    session_id: 'main',
    from: 'script',
    job_id: 'job-dev',
    can_stop: true,
  }
  engine.servers = [server, { ...server, id: 's-2', port: 4000, job_id: 'x' }]
  await render({ runs: [run()] })
  expect(view.textContent).toContain('dev is running1:05')
  expect(button('Open vite on 5173')).toBeUndefined()
  expect(button('Open vite on 4000')).toBeDefined()
  await click('Open dev on 5173')
  expect(engine.calls).toContainEqual([
    'browser::sessions::start',
    { url: 'http://localhost:5173', preview: false },
  ])
})

it('keeps the server in Servers while the scripts are hidden', async () => {
  window.localStorage.setItem('iii-context-hidden', '["project:scripts"]')
  engine.servers = [
    {
      id: 's-1',
      port: 5173,
      host: '127.0.0.1',
      url: 'http://localhost:5173',
      name: 'vite',
      session_id: 'main',
      job_id: 'job-dev',
      can_stop: true,
    },
  ]
  await render({ runs: [run()] })
  expect(button('Run dev')).toBeUndefined()
  expect(button('Open vite on 5173')).toBeDefined()
})

it('reads the output of a running script only while it is open', async () => {
  const reads = () => engine.calls.filter(([id]) => id === 'shell::status')
  engine.output = 'ready in 300 ms\n'
  await render({ runs: [run()] })
  expect(reads()).toHaveLength(0)
  await click('Output of dev')
  expect(view.textContent).toContain('ready in 300 ms')
  const before = reads().length
  await click('Output of dev')
  expect(view.textContent).not.toContain('ready in 300 ms')
  expect(reads()).toHaveLength(before)
})

it('says why one failed, with its last lines, and can run it again', async () => {
  await render({
    runs: [
      run({
        state: 'failed',
        durationMs: 4000,
        exitCode: 1,
        output: 'port in use',
      }),
    ],
  })
  expect(view.textContent).toContain('dev failed after 4 s with exit code 1')
  expect(view.textContent).toContain('port in use')
  await click('Run dev')
  expect(started()).toEqual(['pnpm dev'])
  expect(view.textContent).not.toContain('port in use')
})
