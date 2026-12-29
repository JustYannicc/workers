// @vitest-environment jsdom

import { act, type ComponentProps, type ReactNode, useState } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { SOONEST_MS } from '@/components/pull-request/use-second-click'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import {
  type ContextItems,
  parseContextItems,
} from '@/lib/backend/context-items'
import type { SessionObserverInfo } from '@/lib/backend/observers'
import { NO_ANSWER, NOT_YET } from '@/lib/chat-aside'
import { resetFoldedGroups, setSectionHidden } from '@/lib/context-groups'
import { resetKnownChecksForTests } from '@/lib/known-checks'
import { sureLabel } from '@/lib/merge-button'
import { scopedContextSection } from '@/lib/ui-loader'
import { registerExtContextSection } from '@/lib/ui-slots'
import type { Conversation, Message } from '@/types/chat'
import type {
  ContextSectionProps,
  ContextSectionSummary,
} from '@/types/injectable-ui'
import type { FinishedChecklist } from './checklist/checklist'
;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

const mocks = vi.hoisted(() => ({
  call: vi.fn(),
  observe: vi.fn(),
  requestPanelOpen: vi.fn(),
  askAgent: vi.fn(),
  dismiss: vi.fn(),
  unregister: vi.fn(),
  autoFix: vi.fn(),
  openConversation: vi.fn(),
  followLink: vi.fn(),
  beside: vi.fn(),
  needsOpener: vi.fn(),
}))

vi.mock('@/lib/follow-link', () => ({ followLink: mocks.followLink }))

vi.mock('@/lib/open-item', async (original) => ({
  ...(await original<typeof import('@/lib/open-item')>()),
  openItemHere: mocks.beside,
  useNeedsOpener: mocks.needsOpener,
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: () =>
    Promise.resolve({
      call: mocks.call,
      observe: mocks.observe,
      on: () => () => {},
      browserId: 'tab',
    }),
}))
vi.mock('@/lib/backend/folders', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  listSavedFolders: async () => [
    { path: '/work/other', name: 'other', last_used_at: 1 },
  ],
  upsertSavedFolder: async (path: string) => ({
    path,
    name: 'other',
    last_used_at: 2,
  }),
}))
vi.mock('@/lib/working-dir', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  validateWorkspaceDir: async (path: string) => ({ ok: true, path }),
}))
vi.mock('@/lib/panel-context', () => ({
  requestPanelOpen: mocks.requestPanelOpen,
}))

import {
  LIVE_CHECKS_MS,
  MISSED_READS,
  SLOW_ROUND,
} from '@/hooks/use-live-checks'
import { ChatContextPanel, type ChatFolderChoice } from './ChatContextPanel'

const GIT: Record<string, string> = {
  status: '## feat/x...origin/feat/x [ahead 2]\n M a.ts\n?? b.ts\n',
  diff: '5\t1\ta.ts\n',
}

function respond(fn: string, payload: Record<string, unknown> = {}) {
  if (fn === 'ade::context::list') return Promise.resolve({ items: [] })
  if (fn === 'shell::scm::repository')
    return Promise.resolve({ repository: 'o/r', host: 'github.com' })
  if (fn === 'shell::exec') {
    const args = payload.args as string[]
    const verb = args.find((arg) => arg in GIT) ?? ''
    return Promise.resolve({ exit_code: 0, stdout: GIT[verb] ?? '' })
  }
  if (fn === 'github::exec') {
    const args = payload.args as string[]
    const out = (value: unknown) =>
      Promise.resolve({
        value: { exit_code: 0, stdout: JSON.stringify(value), stderr: '' },
      })
    if (args[1] === 'list') {
      return out([
        {
          number: 9,
          title: 'Branch PR',
          url: 'https://github.com/o/r/pull/9',
          state: 'OPEN',
          headRefName: 'feat/x',
          additions: 447,
          deletions: 50,
          autoMergeRequest: null,
          mergeable: 'MERGEABLE',
          mergeStateStatus: 'BLOCKED',
          reviewDecision: 'REVIEW_REQUIRED',
          baseRefName: 'main',
          headRefOid: 'c0ffee1234567890',
        },
      ])
    }
    if (args[1] === 'checks') return out([{ bucket: 'fail' }])
    if (args[0] === 'api') {
      return Promise.resolve({
        value: { exit_code: 0, stdout: 'me\n', stderr: '' },
      })
    }
    if (args[1] === 'view') {
      return out({
        state: 'OPEN',
        mergeable: 'MERGEABLE',
        reviews: [{ author: { login: 'bot' }, state: 'COMMENTED' }],
      })
    }
    return Promise.resolve({ value: { exit_code: 0, stdout: '', stderr: '' } })
  }
  if (fn === 'kanban::config::info') {
    return Promise.resolve({
      columns: [
        { id: 'in_review', label: 'In review' },
        { id: 'done', label: 'Done' },
      ],
    })
  }
  if (fn === 'kanban::ticket::list') {
    return Promise.resolve({
      tickets: [
        ticketRow('u-141', 'KAN-141', 'Filters by label', 'in_review', 'high'),
        ticketRow('u-117', 'KAN-117', 'Empty board', 'done', 'low'),
      ],
    })
  }
  return Promise.reject(new Error(`unexpected ${fn}`))
}

function ticketRow(
  id: string,
  key: string,
  title: string,
  status: string,
  priority: string,
) {
  return { id, key, title, status, priority, deleted_at: null }
}

function chat(id: string, extra: Partial<Conversation> = {}): Conversation {
  return {
    id,
    title: id,
    model: null,
    messages: [],
    createdAt: 1,
    updatedAt: Date.now(),
    ...extra,
  }
}

const say = (content: string): Message => ({
  id: `m-${content.length}`,
  role: 'assistant',
  content,
  createdAt: 1,
})

/** The pane around it keeps what the Project section is asked to open. */
function Panel(props: ComponentProps<typeof ChatContextPanel>) {
  const [asked, setAsked] = useState(false)
  return (
    <ChatContextPanel {...props} branchAsked={asked} onBranchAsked={setAsked} />
  )
}

let root: Root | null = null
let container: HTMLElement | null = null

async function render(
  main: Conversation,
  {
    conversations = [main],
    active = true,
    connectionState = 'connected',
    githubAvailable = true,
    kanbanAvailable = false,
    observers = [],
    finishedChecklists,
    phone,
    folder,
    rerender = false,
    items,
  }: {
    conversations?: Conversation[]
    active?: boolean
    connectionState?: 'connected' | 'reconnecting'
    githubAvailable?: boolean
    kanbanAvailable?: boolean
    observers?: SessionObserverInfo[]
    finishedChecklists?: FinishedChecklist[]
    phone?: boolean
    folder?: ChatFolderChoice
    /** What the engine gathered from the whole chat. */
    items?: ContextItems
    /** Render again into the root of the last render (new props). */
    rerender?: boolean
  } = {},
) {
  if (!rerender || !root || !container) {
    container = document.createElement('div')
    document.body.appendChild(container)
    root = createRoot(container)
  }
  await act(async () => {
    root?.render(
      <TooltipProvider delay={0}>
        <Panel
          conversation={main}
          conversations={conversations}
          connectionState={connectionState}
          observers={observers}
          onDisposeObserver={mocks.unregister}
          onOpenConversation={mocks.openConversation}
          shellAvailable
          githubAvailable={githubAvailable}
          kanbanAvailable={kanbanAvailable}
          active={active}
          onAskAgent={mocks.askAgent}
          onDismissPullRequest={mocks.dismiss}
          onAutoFixChange={mocks.autoFix}
          finishedChecklists={finishedChecklists}
          phone={phone}
          folder={folder}
          items={items}
        />
      </TooltipProvider>,
    )
  })
  // The git read, then the PR read it unlocks, then their state updates.
  for (let i = 0; i < 4; i += 1) {
    await act(async () => {
      if (vi.isFakeTimers()) await vi.advanceTimersByTimeAsync(0)
      else await new Promise((resolve) => setTimeout(resolve, 0))
    })
  }
  return container
}

const byText = (text: string) =>
  [...(container?.querySelectorAll('*') ?? [])].find(
    (el) => el.childElementCount === 0 && el.textContent?.trim() === text,
  ) as HTMLElement | undefined

beforeEach(() => {
  window.localStorage.clear()
  resetFoldedGroups()
  mocks.call.mockReset()
  mocks.call.mockImplementation(respond)
  mocks.observe.mockReset()
  mocks.requestPanelOpen.mockReset()
  mocks.askAgent.mockReset()
  mocks.dismiss.mockReset()
  mocks.unregister.mockReset()
  mocks.autoFix.mockReset()
  mocks.openConversation.mockReset()
  mocks.beside.mockReset().mockReturnValue(false)
})

afterEach(() => {
  resetKnownChecksForTests()
  act(() => root?.unmount())
  container?.remove()
  root = null
  container = null
})

describe('ChatContextPanel', () => {
  it('opens the folder in an editor from its menu', async () => {
    const view = await render(chat('main', { workingDir: '/work/repo' }))
    await act(async () =>
      view
        .querySelector<HTMLElement>('[aria-label="Folder /work/repo"]')
        ?.click(),
    )
    const rows = [
      ...document.querySelectorAll<HTMLElement>('[role="menuitem"]'),
    ]
    await act(async () =>
      rows.find((row) => row.textContent?.includes('Open in Cursor'))?.click(),
    )
    expect(mocks.followLink).toHaveBeenCalledExactlyOnceWith(
      'cursor://file/work/repo?windowId=_blank',
    )
  })

  it('shows the folder, branch, grouped changes and the branch PR', async () => {
    const view = await render(chat('main', { workingDir: '/work/repo' }))
    const text = view.textContent ?? ''
    expect(text).toContain('repo')
    expect(text).toContain('feat/x')
    expect(text).toContain('2 ahead')
    expect(text).toContain('2 changed files')
    expect(text).toContain('+5')
    expect(text).toContain('−1')
    expect(text).toContain('Branch PR')
    expect(text).toContain('#9 · open')
    expect(text).toContain('1 failing')
  })

  it('opens a pull request beside the chat, else on the website', async () => {
    const website = vi.spyOn(window, 'open').mockReturnValue(null)
    const view = await render(chat('main', { workingDir: '/work/repo' }))
    const url = 'https://github.com/o/r/pull/9'
    const row = view.querySelector('[aria-label^="#9 Branch"]') as HTMLElement
    const press = (type: string, how: MouseEventInit = {}) =>
      act(() => {
        const init = { bubbles: true, cancelable: true, ...how }
        row.dispatchEvent(new MouseEvent(type, init))
      })
    // Without the accounts at hand every click would go to the website.
    expect(mocks.needsOpener).toHaveBeenLastCalledWith(true)
    mocks.beside.mockReturnValue(true)
    press('click')
    expect(mocks.beside.mock.calls).toEqual([[url]])
    expect(website).not.toHaveBeenCalled()

    // As a link takes them.
    press('click', { metaKey: true })
    press('click', { ctrlKey: true })
    press('auxclick', { button: 1 })
    press('auxclick', { button: 2 })
    // One of the row's own buttons isn't the row.
    const inner = row.appendChild(document.createElement('a'))
    act(() => {
      const init = { bubbles: true, cancelable: true, button: 1 }
      inner.dispatchEvent(new MouseEvent('auxclick', init))
    })
    inner.remove()
    expect(mocks.beside).toHaveBeenCalledTimes(1)
    expect(website.mock.calls.map(([to]) => to)).toEqual([url, url, url])

    // The page can't show it.
    mocks.beside.mockReturnValue(false)
    press('click')
    expect(website).toHaveBeenCalledTimes(4)
    website.mockRestore()
  })

  it('opens an issue among the links beside the chat as well', async () => {
    const website = vi.spyOn(window, 'open').mockReturnValue(null)
    const issue = 'https://code.example/quay/tide/issues/7'
    await render(
      chat('main', { messages: [say(`${issue} and https://docs.rs/b`)] }),
    )
    expect(mocks.needsOpener).toHaveBeenLastCalledWith(true)
    const press = (url: string) =>
      act(() => byText(url)?.closest('button')?.click())
    mocks.beside.mockReturnValue(true)
    press(issue)
    expect(mocks.beside.mock.calls).toEqual([[issue]])
    expect(website).not.toHaveBeenCalled()
    mocks.beside.mockReturnValue(false)
    press('https://docs.rs/b')
    expect(website.mock.calls[0]?.[0]).toBe('https://docs.rs/b')
    website.mockRestore()
  })

  it('opens the IDE source control from the changes row', async () => {
    await render(chat('main', { workingDir: '/work/repo' }))
    act(() => byText('2 changed files')?.click())
    expect(mocks.requestPanelOpen).toHaveBeenCalledWith({
      pageId: 'ide',
      context: { type: 'source-control', cwd: '/work/repo' },
    })
  })

  it('lists each changed file in Changes and opens it in the IDE', async () => {
    const view = await render(chat('main', { workingDir: '/work/repo' }))
    const changes =
      view.querySelector<HTMLElement>('[data-section="changes"]') ??
      [...view.querySelectorAll<HTMLElement>('section, div')].find((el) =>
        el.textContent?.startsWith('Changes'),
      )
    expect(changes?.textContent).toContain('a.ts')
    expect(changes?.textContent).toContain('b.ts')
    const modified = view.querySelector('[aria-label="a.ts, modified"]')
    const created = view.querySelector('[aria-label="b.ts, created"]')
    expect(modified?.textContent).toContain('M')
    expect(modified?.textContent).toContain('+5')
    expect(created?.textContent).toContain('A')
    act(() => (modified as HTMLElement | null)?.click())
    expect(mocks.requestPanelOpen).toHaveBeenCalledWith({
      pageId: 'ide',
      context: { type: 'file', path: '/work/repo/a.ts' },
    })
  })

  it('keeps row status out of the slot the recipe hides on hover', async () => {
    await render(chat('main', { workingDir: '/work/repo' }))
    for (const text of ['+5', '2 ahead']) {
      expect(byText(text)?.closest('.iii-ui-tree-item__trailing')).toBeNull()
    }
  })

  it('never nests a button inside a button-role row', async () => {
    const view = await render(
      chat('main', {
        workingDir: '/work/repo',
        messages: [say('see https://docs.example.com/guide')],
      }),
    )
    expect(view.querySelectorAll('[role="button"] button')).toHaveLength(0)
    expect(view.querySelectorAll('button button')).toHaveLength(0)
  })

  it('shows six sub-agents and the rest a page at a time', async () => {
    const main = chat('main')
    const children = Array.from({ length: 9 }, (_, i) =>
      chat(`id-${i + 1}`, {
        title: `helper-${i + 1}`,
        parentId: 'main',
        status: 'working',
        createdAt: 100 - i,
      }),
    )
    const view = await render(main, { conversations: [main, ...children] })
    const rows = () => view.querySelectorAll('[data-lineage-row]').length
    expect(rows()).toBe(6)
    const more = [...view.querySelectorAll('button')].find((el) =>
      el.textContent?.includes('Show 3 more'),
    )
    act(() => more?.click())
    expect(rows()).toBe(9)
    expect(view.textContent).toContain('helper-9')
  })

  it('lists sub-agents of every depth in tree order, whatever their status', async () => {
    const main = chat('main')
    const done = chat('d', {
      title: 'done-child',
      parentId: 'main',
      status: 'done',
    })
    const running = chat('r', {
      title: 'running-grandchild',
      parentId: 'd',
      status: 'working',
    })
    const view = await render(main, { conversations: [main, done, running] })
    const text = view.textContent ?? ''
    expect(text).toContain('running-grandchild')
    // The parent before its child: a row never jumps when its status
    // changes, which is what opening it does.
    expect(text.indexOf('done-child')).toBeLessThan(
      text.indexOf('running-grandchild'),
    )
  })

  it('lists the parent, a fork and a sub-agent in one section', async () => {
    const main = chat('main', { title: 'Plan', parentId: 'boss' })
    const view = await render(main, {
      conversations: [
        main,
        chat('boss', { title: 'Release' }),
        chat('f', { title: 'Another way', forkedFrom: 'main' }),
        chat('a', { title: 'Read the code', parentId: 'main', status: 'done' }),
        chat('b', {
          title: 'Read the tests',
          parentId: 'a',
          status: 'working',
        }),
      ],
    })
    const section = view.querySelector('section[aria-label="Related chats"]')
    expect(
      [...(section?.querySelectorAll('[data-lineage-row]') ?? [])].map((row) =>
        row.getAttribute('data-lineage-kind'),
      ),
    ).toEqual(['parent', 'fork', 'subagent', 'subagent'])
    // The child of a child is in a list under its own parent.
    expect(
      section
        ?.querySelector('ul[aria-label="Under Read the code"]')
        ?.querySelector('[data-lineage-row="b"]'),
    ).toBeTruthy()
    act(() =>
      section
        ?.querySelector<HTMLElement>('[aria-label^="Open Release, parent"]')
        ?.click(),
    )
    expect(mocks.openConversation).toHaveBeenCalledWith('boss')
  })

  it('survives a link with a malformed escape', async () => {
    const view = await render(
      chat('main', {
        messages: [say('call https://api.example.com/users/%s now')],
      }),
    )
    expect(view.textContent).toContain('users/%s')
  })

  it('reads nothing while the panel is out of sight', async () => {
    await render(chat('main', { workingDir: '/work/repo' }), { active: false })
    expect(mocks.call).not.toHaveBeenCalled()
  })

  it('reads the branch PR with gh when the github worker is absent', async () => {
    mocks.call.mockImplementation(
      (fn: string, payload: Record<string, unknown> = {}) => {
        if (fn === 'shell::exec' && payload.command === 'gh') {
          return Promise.resolve({
            exit_code: 0,
            stdout: JSON.stringify([
              {
                number: 12,
                title: 'Via gh',
                url: 'https://github.com/o/r/pull/12',
                state: 'MERGED',
                headRefName: 'feat/x',
              },
            ]),
          })
        }
        return respond(fn, payload)
      },
    )
    const view = await render(chat('main', { workingDir: '/work/repo' }), {
      githubAvailable: false,
    })
    expect(view.textContent).toContain('Via gh')
    expect(
      mocks.call.mock.calls.some(([fn]) => fn.startsWith('github::')),
    ).toBe(false)
  })

  it('lists the pictures and files of the chat under Assets', async () => {
    const write = (
      id: string,
      functionId: string,
      path: string,
      output: unknown = { bytes_written: 5 },
    ): Message => ({
      id,
      role: 'function-call',
      functionId,
      input: { path, content: 'hello' },
      output,
      createdAt: 2,
    })
    const view = await render(
      chat('main', {
        workingDir: '/work/repo',
        messages: [
          {
            id: 'u1',
            role: 'user',
            content: 'see',
            createdAt: 1,
            attachments: [
              {
                id: 'a1',
                name: 'shot.png',
                size: 3,
                type: 'image/png',
                dataUrl: 'data:image/png;base64,AAAA',
              },
              {
                id: 'a2',
                name: 'spec.pdf',
                size: 2048,
                type: 'application/pdf',
                attachmentId: 'att-2',
              },
            ],
          },
          write('w1', 'shell::fs::write', '/tmp/out/report.html'),
          // Inside the folder: already among its changes.
          write('w2', 'shell::fs::write', '/work/repo/src/a.ts'),
          write('w3', 'shell::fs::write', '/tmp/out/failed.txt', {
            error: { kind: 'io' },
          }),
          write('w4', 'sandbox::fs::write', '/workspace/out.txt'),
        ],
      }),
    )
    // Assets split into Images and Attachments (chat-projects D11).
    const pictures = view.querySelector('section[aria-label="Images"]')
    expect(pictures?.querySelector('button')?.textContent).toContain('1')
    expect(pictures?.querySelector('[data-direction="sent"]')).not.toBeNull()
    const assets = view.querySelector('section[aria-label="Attachments"]')
    expect(assets?.querySelector('button')?.textContent).toContain('2')
    const img = view.querySelector('img[src="data:image/png;base64,AAAA"]')
    expect(img?.closest('button')?.getAttribute('aria-label')).toBe(
      'View shot.png',
    )
    expect(assets?.textContent).toContain('2kb')
    expect(assets?.textContent).not.toContain('a.ts')
    expect(assets?.textContent).not.toContain('failed.txt')
    expect(assets?.textContent).not.toContain('out.txt')
    expect(
      view.querySelector('button[aria-label="Download spec.pdf"]'),
    ).not.toBeNull()
    act(() =>
      (
        view.querySelector(
          'button[aria-label="Open report.html in the IDE"]',
        ) as HTMLButtonElement
      ).click(),
    )
    expect(mocks.requestPanelOpen).toHaveBeenCalledWith({
      pageId: 'ide',
      context: { type: 'file', path: '/tmp/out/report.html' },
    })
  })

  it('folds a group to its brief and remembers it', async () => {
    const main = chat('main', {
      messages: [say('see https://example.com/a and https://docs.rs/b')],
    })
    let view = await render(main)
    const header = () =>
      view.querySelector(
        'section[aria-label="Links"] button[aria-expanded]',
      ) as HTMLButtonElement
    expect(header().getAttribute('aria-expanded')).toBe('true')
    act(() => header().click())
    expect(header().getAttribute('aria-expanded')).toBe('false')
    expect(header().textContent).toContain('example.com · docs.rs')
    expect(view.querySelector('section[aria-label="Links"] a')).toBeNull()
    expect(byText('https://example.com/a')).toBeUndefined()

    act(() => root?.unmount())
    container?.remove()
    view = await render(main)
    expect(header().getAttribute('aria-expanded')).toBe('false')
    act(() => header().click())
    expect(header().getAttribute('aria-expanded')).toBe('true')
  })

  describe('sections', () => {
    const labels = (view: HTMLElement) =>
      [...view.querySelectorAll('section[data-reorder-item]')]
        .filter((section) => !(section as HTMLElement).hidden)
        .map((section) => section.getAttribute('aria-label'))
    const withLinks = chat('main', {
      messages: [say('see https://example.com/a')],
    })

    it('follows the order kept in this browser and leaves hidden ones out', async () => {
      window.localStorage.setItem(
        'iii-context-order',
        JSON.stringify(['links', 'project']),
      )
      expect(labels(await render(withLinks))).toEqual([
        'Links',
        'Tracking',
        'Project',
      ])

      act(() => root?.unmount())
      container?.remove()
      resetFoldedGroups()
      window.localStorage.setItem(
        'iii-context-hidden',
        JSON.stringify(['project']),
      )
      expect(labels(await render(withLinks))).toEqual(['Links', 'Tracking'])
    })

    it('moves a section with its handle and keeps the move', async () => {
      const view = await render(withLinks)
      // The common sections first, then the ADE's own (D11).
      expect(labels(view)).toEqual(['Links', 'Tracking', 'Project'])
      const handle = view.querySelector(
        'button[aria-label="Move Project"]',
      ) as HTMLButtonElement
      act(() => {
        handle.dispatchEvent(
          new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }),
        )
      })
      expect(labels(view)).toEqual(['Links', 'Project', 'Tracking'])
      const kept: string[] = JSON.parse(
        window.localStorage.getItem('iii-context-order') ?? '[]',
      )
      expect(kept.indexOf('project')).toBeLessThan(kept.indexOf('tracking'))
    })

    it("places a worker's section by its order among the panel's own", async () => {
      const dispose = registerExtContextSection({
        id: 'flow-runs',
        title: 'Flow runs',
        // Between Links (400) and Attachments (500).
        order: 450,
        scope: 'flow',
        path: 'flow/ui.js',
        render: () => <p>runs</p>,
      })
      try {
        const view = await render(withLinks)
        expect(labels(view)).toEqual([
          'Links',
          'Flow runs',
          'Tracking',
          'Project',
        ])
      } finally {
        dispose()
      }
    })

    it("shows a worker's section with its summary, folded or empty", async () => {
      let report: (summary: ContextSectionSummary) => void = () => {}
      let open: boolean | undefined
      const dispose = registerExtContextSection({
        id: 'sentinel-errors',
        title: 'Sentinel errors',
        order: 50,
        scope: 'sentinel',
        path: 'sentinel/ui.js',
        render: (props) => {
          report = props.setSummary
          open = props.open
          return <p>errors of {props.sessionId}</p>
        },
      })
      try {
        const view = await render(withLinks)
        expect(labels(view)).toEqual([
          'Sentinel errors',
          'Links',
          'Tracking',
          'Project',
        ])
        const section = () =>
          view.querySelector(
            'section[aria-label="Sentinel errors"]',
          ) as HTMLElement
        const header = () =>
          section().querySelector('button[aria-expanded]') as HTMLButtonElement
        expect(header().textContent).toContain('sentinel')
        expect(section().textContent).toContain('errors of main')
        expect(open).toBe(true)

        act(() =>
          report({
            // A count the brief does not spell, so only the badge can show it.
            count: 9,
            brief: '2 new errors',
            tone: 'alert',
            live: '1 running',
          }),
        )
        expect(header().textContent).toContain('1 running')
        act(() => header().click())
        // Folded, the body stays mounted so its summary keeps up.
        expect(open).toBe(false)
        expect(header().textContent).toContain('2 new errors')
        expect(header().textContent).toContain('9')
        expect(header().textContent).toContain('1 running')
        expect(header().querySelector('.pulse-dot')).not.toBeNull()
        expect(section().textContent).toContain('errors of main')

        act(() => report({ empty: true }))
        expect(section().hidden).toBe(true)
        expect(labels(view)).toEqual(['Links', 'Tracking', 'Project'])
      } finally {
        dispose()
      }
    })

    describe('that shows some of the observers', () => {
      const observers: SessionObserverInfo[] = [
        {
          id: 'tick',
          functionId: 'cron::on-tick',
          label: 'Look at the build',
          args: { expression: '0 0 * * * *' },
          delivery: { kind: 'notify' },
        },
        {
          id: 'state',
          functionId: 'state::on-changed',
          label: 'Watch the orders',
          delivery: { kind: 'notify' },
        },
      ]
      let given: ContextSectionProps | undefined
      const register = (render?: (props: ContextSectionProps) => ReactNode) =>
        registerExtContextSection({
          id: 'cron-schedules',
          title: 'Schedules',
          order: 860,
          observes: ['cron::on-tick'],
          scope: 'cron',
          path: 'cron/page.js',
          render: (props) => {
            given = props
            return render?.(props) ?? <p>schedules</p>
          },
        })
      const own = (view: HTMLElement) =>
        [...view.querySelectorAll('[data-observer-row]')].map(
          (row) => row.textContent ?? '',
        )

      it('leaves them out of Observers while the section says it draws them', async () => {
        const dispose = register()
        try {
          const view = await render(chat('main'), { observers })
          expect(given?.observers).toEqual([
            {
              id: 'tick',
              functionId: 'cron::on-tick',
              label: expect.any(String),
              args: { expression: '0 0 * * * *' },
              ended: false,
              removable: true,
              events: 0,
            },
          ])
          // Not said yet: nothing may be missing from both.
          expect(own(view)).toHaveLength(2)

          act(() => given?.setSummary({ count: 1, observers: true }))
          expect(own(view)).toHaveLength(1)
          expect(own(view)[0]).toContain('Watch the orders')

          act(() => given?.setSummary({}))
          expect(own(view)).toHaveLength(2)
        } finally {
          dispose()
        }
      })

      it('has them back when the section is hidden or its worker leaves', async () => {
        const dispose = register()
        const view = await render(chat('main'), { observers })
        act(() => given?.setSummary({ observers: true }))
        expect(own(view)).toHaveLength(1)
        act(() => setSectionHidden('cron-schedules', true))
        expect(own(view)).toHaveLength(2)
        act(() => setSectionHidden('cron-schedules', false))
        act(() => given?.setSummary({ observers: true }))
        expect(own(view)).toHaveLength(1)
        act(() => dispose())
        expect(own(view)).toHaveLength(2)
      })

      it('has them back when the section crashes', async () => {
        const error = vi.spyOn(console, 'error').mockImplementation(() => {})
        let crash: () => void = () => {}
        const dispose = registerExtContextSection({
          id: 'cron-schedules',
          title: 'Schedules',
          observes: ['cron::on-tick'],
          scope: 'cron',
          path: 'cron/page.js',
          render: scopedContextSection('cron', 'cron/page.js', (props) => {
            const [crashed, setCrashed] = useState(false)
            crash = () => setCrashed(true)
            given = props
            if (crashed) throw new Error('boom')
            return <p>schedules</p>
          }),
        })
        try {
          const view = await render(chat('main'), { observers })
          act(() => given?.setSummary({ observers: true }))
          expect(own(view)).toHaveLength(1)
          act(() => crash())
          expect(view.textContent).toContain('extension crashed')
          expect(own(view)).toHaveLength(2)
        } finally {
          dispose()
          error.mockRestore()
        }
      })

      it("opens and removes one in the panel's own dialogs", async () => {
        const dispose = register()
        try {
          await render(chat('main'), { observers })
          act(() => given?.setSummary({ observers: true }))
          await act(async () => given?.openObserver?.('tick'))
          expect(document.querySelector('[role="dialog"]')).not.toBeNull()
          await act(async () => given?.removeObserver?.('tick'))
          // It asks first.
          expect(document.body.textContent).toContain('Remove this observer?')
          expect(mocks.unregister).not.toHaveBeenCalled()
        } finally {
          dispose()
        }
      })

      it('gives a section that asks for none nothing', async () => {
        const dispose = registerExtContextSection({
          id: 'flow-runs',
          title: 'Flow runs',
          scope: 'flow',
          path: 'flow/ui.js',
          render: (props) => {
            given = props
            return <p>runs</p>
          },
        })
        try {
          const view = await render(chat('main'), { observers })
          expect(given?.observers).toBeUndefined()
          act(() => given?.setSummary({ observers: true }))
          expect(own(view)).toHaveLength(2)
        } finally {
          dispose()
        }
      })
    })

    it("keeps the panel's own sections from a worker's id", async () => {
      const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
      const dispose = registerExtContextSection({
        id: 'project',
        title: 'Not the project',
        scope: 'rogue',
        path: 'rogue/ui.js',
        render: () => <p>rogue body</p>,
      })
      try {
        const view = await render(withLinks)
        expect(labels(view)).toEqual(['Links', 'Tracking', 'Project'])
        expect(view.textContent).not.toContain('rogue body')
        expect(warn).toHaveBeenCalled()
      } finally {
        dispose()
        warn.mockRestore()
      }
    })

    it('starts a replaced worker section afresh', async () => {
      const section = (render: (props: ContextSectionProps) => ReactNode) => ({
        id: 'sentinel-errors',
        title: 'Sentinel',
        scope: 'sentinel',
        path: 'sentinel/ui.js',
        render,
      })
      let report: (summary: ContextSectionSummary) => void = () => {}
      const disposeOld = registerExtContextSection(
        section(({ setSummary }) => {
          report = setSummary
          return <p>old body</p>
        }),
      )
      const view = await render(withLinks)
      const header = () =>
        view.querySelector(
          'section[aria-label="Sentinel"] button[aria-expanded]',
        )
      // The worker's name reads as the title: it is not said twice.
      expect(header()?.textContent).not.toContain('sentinel')
      act(() => report({ count: 7 }))
      const count = () => header()?.textContent?.includes('7')
      expect(count()).toBe(true)
      // A hot reload registers the new script, then disposes the old one.
      const disposeNew = registerExtContextSection(
        section(() => <p>new body</p>),
      )
      act(() => disposeOld())
      expect(view.textContent).toContain('new body')
      expect(count()).toBe(false)
      disposeNew()
    })
  })

  describe('pull request actions', () => {
    const open = async () => {
      const view = await render(chat('main', { workingDir: '/work/repo' }))
      const trigger = view.querySelector(
        'button[aria-label="Actions for o/r#9"]',
      ) as HTMLButtonElement
      await act(async () => {
        // A Base UI menu trigger opens on the click (jsdom has no pointer
        // type for the mousedown path).
        trigger.click()
      })
      return view
    }
    const item = (name: string) =>
      [...document.querySelectorAll('[role^="menuitem"]')].find((el) =>
        el.textContent?.startsWith(name),
      ) as HTMLElement | undefined
    const ghCalls = () =>
      mocks.call.mock.calls
        .filter(([fn]) => fn === 'github::exec')
        .map(([, payload]) => (payload.args as string[]).join(' '))

    it('shows counts and failing checks, and offers the actions', async () => {
      const view = await open()
      const row = view.querySelector('section[aria-label="Pull requests and issues"]')
      // One piece, so that a narrow line leaves out both or none.
      expect(
        [...(row?.querySelectorAll('span') ?? [])].some(
          (el) =>
            el.textContent === '+447−50' && el.classList.contains('shrink-0'),
        ),
      ).toBe(true)
      expect(row?.textContent).toContain('1 failing')
      expect(
        [...document.querySelectorAll('[role^="menuitem"]')].map(
          (el) => el.textContent,
        ),
      ).toEqual([
        'Open on GitHub',
        'Copy link',
        'View changes',
        'Auto-fix',
        'Merge when ready',
        'Convert to draft',
        'Dismiss',
      ])
      // The two settings show their box even while off.
      for (const label of ['Auto-fix', 'Merge when ready']) {
        expect(item(label)?.getAttribute('role')).toBe('menuitemcheckbox')
        expect(item(label)?.getAttribute('aria-checked')).toBe('false')
        expect(
          item(label)?.querySelector('[data-menu-checkbox]'),
        ).not.toBeNull()
      }
    })

    it('counts running checks, and reads them again until they end', async () => {
      const buckets = (pending: number) =>
        Array.from({ length: 22 }, (_, i) => ({
          bucket: i < pending ? 'pending' : 'pass',
        }))
      let checks: { bucket: string }[] | null = [
        ...buckets(9),
        { bucket: 'skipping' },
      ]
      mocks.call.mockImplementation((fn: string, payload) =>
        fn === 'github::exec' && payload.args[1] === 'checks'
          ? Promise.resolve({
              value: {
                exit_code: 8,
                stdout: checks ? JSON.stringify(checks) : '',
                stderr: '',
              },
            })
          : respond(fn, payload),
      )
      const timers = vi.spyOn(window, 'setInterval')
      // An answer is shared for a while: a round is really later here.
      let now = Date.now()
      const clock = vi.spyOn(Date, 'now').mockImplementation(() => now)
      const view = await render(chat('main', { workingDir: '/work/repo' }))
      const section = view.querySelector(
        'section[aria-label="Pull requests and issues"]',
      )
      expect(section?.textContent).toContain('9 of 22 running')
      expect(
        view.querySelector('[aria-label$="checks: 9 of 22 running"]'),
      ).not.toBeNull()

      const tick = async () => {
        const live = timers.mock.calls
          .filter(([, every]) => every === LIVE_CHECKS_MS)
          .at(-1)?.[0] as () => void
        now += LIVE_CHECKS_MS
        await act(async () => {
          live()
          await new Promise((resolve) => setTimeout(resolve, 0))
        })
      }
      checks = buckets(3)
      await tick()
      expect(section?.textContent).toContain('3 of 22 running')
      expect(ghCalls().filter((c) => c.startsWith('pr list'))).toHaveLength(1)

      // `gh` stops answering: the count stays, and no longer looks live.
      expect(section?.querySelector('.pulse-dot')).not.toBeNull()
      checks = null
      for (let i = 0; i < MISSED_READS; i++) await tick()
      expect(section?.textContent).toContain('last known: 3 of 22 running')
      expect(section?.querySelector('.pulse-dot')).toBeNull()

      checks = buckets(0)
      for (let i = 0; i < SLOW_ROUND; i++) await tick()
      await tick()
      expect(section?.textContent).toContain('22 passed')
      // It may have merged by itself: the pull request is read once more.
      await act(async () => {
        await new Promise((resolve) => setTimeout(resolve, 0))
      })
      expect(ghCalls().filter((c) => c.startsWith('pr list'))).toHaveLength(2)
      timers.mockRestore()
      clock.mockRestore()
    })

    it('observes a watched pull request while it is connected and in sight', async () => {
      const gone = vi.fn()
      let events = ['ci', 'pr']
      let silent = false
      const observed = vi.fn()
      // The panel observes the folder's files too.
      mocks.observe.mockImplementation((source) => {
        if (source.function_id !== 'github::pr::on-event') return () => {}
        observed(source)
        return gone
      })
      mocks.call.mockImplementation((fn: string, payload) =>
        fn !== 'github::pr::watch-status'
          ? respond(fn, payload)
          : silent
            ? Promise.reject(new Error('no answer'))
            : Promise.resolve({
                watch_id: 'w1',
                repo: 'o/r',
                number: 9,
                status: 'active',
                events,
                snapshot: { state: 'open' },
                health: { held_events: 0 },
              }),
      )
      const main = chat('main', { workingDir: '/work/repo' })
      const observers: SessionObserverInfo[] = [
        {
          id: 'o1',
          functionId: 'github::pr::on-event',
          args: { watch_id: 'w1' },
          delivery: { kind: 'notify' },
        },
      ]
      await render(main)
      expect(observed).not.toHaveBeenCalled()
      await render(main, { observers, rerender: true })
      expect(observed).toHaveBeenCalledTimes(1)
      expect(observed.mock.calls[0][0]).toMatchObject({
        args: { repo: 'o/r', number: 9 },
      })
      expect(gone).not.toHaveBeenCalled()
      await render(main, {
        observers,
        connectionState: 'reconnecting',
        rerender: true,
      })
      expect(gone).toHaveBeenCalledTimes(1)
      await render(main, { observers, rerender: true })
      expect(observed).toHaveBeenCalledTimes(2)
      await render(main, { observers, active: false, rerender: true })
      expect(gone).toHaveBeenCalledTimes(2)

      // Its state can't be read any more, then it says it leaves checks out.
      await render(main, { observers, rerender: true })
      expect(observed).toHaveBeenCalledTimes(3)
      const focus = () =>
        act(async () => {
          window.dispatchEvent(new Event('focus'))
          await new Promise((resolve) => setTimeout(resolve, 0))
        })
      silent = true
      await focus()
      expect(gone).toHaveBeenCalledTimes(3)
      silent = false
      await focus()
      expect(observed).toHaveBeenCalledTimes(4)
      events = ['comments', 'pr']
      await focus()
      expect(gone).toHaveBeenCalledTimes(4)
      expect(observed).toHaveBeenCalledTimes(4)
    })

    const ghSays = (stdout: string, stderr = '') =>
      Promise.resolve({
        value: { exit_code: stderr ? 1 : 0, stdout, stderr },
      })
    interface Hub {
      /** The row as it is listed. */
      listed?: object
      /** What differs when it is looked at again. */
      now?: object
      /** What GitHub has against the merge. */
      refuses?: string
      /** `gh` is cut off whenever it changes something. */
      cutOff?: boolean
      /** Why nothing can be read. */
      down?: string
    }
    /** A made-up GitHub; what is changed in the answer counts from then on. */
    const github = (hub: Hub) => {
      mocks.call.mockImplementation(async (fn: string, payload) => {
        const { listed = {}, now = {}, refuses = '', down } = hub
        const verb = fn === 'github::exec' ? payload.args?.[1] : ''
        if (verb && down) return ghSays('', down)
        if (hub.cutOff && ['merge', 'ready'].includes(verb))
          return { value: { exit_code: null, stdout: '', timed_out: true } }
        if (verb === 'merge') return ghSays('', refuses)
        if (verb === 'list') {
          const { value } = (await respond(fn, payload)) as {
            value: { stdout: string }
          }
          const [row] = JSON.parse(value.stdout)
          return ghSays(JSON.stringify([{ ...row, ...listed }]))
        }
        if (verb === 'view' && payload.args.at(-1).includes('headRefOid'))
          return ghSays(
            JSON.stringify({
              state: 'OPEN',
              isDraft: false,
              headRefOid: 'c0ffee1234567890',
              baseRefName: 'main',
              mergeable: 'MERGEABLE',
              mergeStateStatus: 'BLOCKED',
              ...listed,
              ...now,
            }),
          )
        return respond(fn, payload)
      })
      return hub
    }
    /** The list is read again, as when the window gets the focus. */
    const reread = async () => {
      await act(async () => void window.dispatchEvent(new Event('focus')))
      for (let i = 0; i < 4; i += 1) await settle()
    }
    const settle = () =>
      act(async () => {
        await new Promise((resolve) => setTimeout(resolve, 0))
      })
    const merges = () => ghCalls().filter((c) => c.startsWith('pr merge'))
    const lists = () => ghCalls().filter((c) => c.startsWith('pr list'))
    const mergeItem = () =>
      [
        ...document.querySelectorAll<HTMLElement>('[role="menuitemcheckbox"]'),
      ].find((el) => !el.textContent?.startsWith('Auto-fix'))
    const label = () => mergeItem()?.getAttribute('aria-label')
    // Only the clock: a second click counts once the words can have been read.
    beforeEach(() => void vi.useFakeTimers({ toFake: ['Date'] }))
    afterEach(() => void vi.useRealTimers())
    const readIt = () => vi.advanceTimersByTime(SOONEST_MS)
    /** One click of a person; `detail` 2 is the second half of a double one. */
    const clickMerge = async (detail = 1) => {
      if (detail === 1) readIt()
      await act(async () => {
        mergeItem()?.dispatchEvent(
          new MouseEvent('click', { bubbles: true, cancelable: true, detail }),
        )
      })
      await settle()
    }
    const press = (key: string, repeat = false) =>
      act(async () => {
        mergeItem()?.dispatchEvent(
          new KeyboardEvent('keydown', {
            key,
            repeat,
            bubbles: true,
            cancelable: true,
          }),
        )
      })
    const merging = {
      commit: 'c0ffee1',
      base: 'main',
      method: 'squash',
      provider: 'github',
    }
    const ASKS = sureLabel('turn-on-auto-merge', merging)

    it('asks in the menu, and the second click hands over the commit the row shows', async () => {
      github({})
      const view = await open()
      expect(mergeItem()?.getAttribute('aria-description')).toContain(
        'o/r#9, commit c0ffee1 into main.',
      )
      await clickMerge()
      expect(merges()).toEqual([])
      expect(label()).toBe(ASKS)
      expect(mergeItem()?.textContent).toContain(ASKS)
      expect(mergeItem()?.textContent).toContain('Now at c0ffee1.')
      const said = [...document.querySelectorAll('[role="status"]')].find(
        (el) => el.textContent === 'Press again to confirm.',
      )
      expect(said).toBeDefined()
      expect(said?.closest('[role="menu"]')).toBeNull()
      await clickMerge()
      expect(merges()).toEqual([
        'pr merge 9 -R o/r --auto --squash --match-head-commit c0ffee1234567890',
      ])
      // The menu is closed, and the keyboard is back where it was opened.
      const trigger = view.querySelector(
        'button[aria-label="Actions for o/r#9"]',
      )
      expect(trigger?.getAttribute('aria-expanded')).toBe('false')
      expect(document.activeElement).toBe(trigger)
      expect(lists()).toHaveLength(2)
    })

    it('says that it merges now when nothing is missing, and does only that', async () => {
      const hub = github({ listed: { mergeStateStatus: 'CLEAN' } })
      const view = await open()
      await clickMerge()
      expect(label()).toBe(sureLabel('merge', merging))
      expect(mergeItem()?.textContent).toContain('Merges at once. If main has')
      await clickMerge()
      expect(merges()).toEqual([
        'pr merge 9 -R o/r --squash --match-head-commit c0ffee1234567890',
      ])
      // Still open after that: it is in a queue, and nobody refused it.
      expect(view.textContent).toContain('Not merged yet')
      expect(view.textContent).toContain(`#9: ${NOT_YET}`)
      // The queue got to it.
      hub.listed = { state: 'MERGED' }
      await reread()
      expect(view.textContent).not.toContain('Not merged yet')
    })

    it('takes a double click and a held key for one', async () => {
      github({})
      await open()
      await clickMerge()
      // A slow one: the half second is over, and it still is the same click.
      readIt()
      await clickMerge(2)
      expect(label()).toBe(ASKS)
      expect(merges()).toEqual([])
      await press('Escape')
      expect(label()).toBe('Merge when ready')
      await press('Enter')
      await press('Enter', true)
      await press('Enter', true)
      expect(label()).toBe(ASKS)
      // Quick presses are one as well, however long they go on.
      for (let i = 0; i < 3; i += 1) {
        vi.advanceTimersByTime(SOONEST_MS - 100)
        await press('Enter')
        expect(label()).toBe(ASKS)
        expect(merges()).toEqual([])
      }
      readIt()
      await press('Enter')
      await settle()
      expect(merges()).toHaveLength(1)
    })

    it('asks again when the three seconds are over and only the timer is late', async () => {
      github({})
      await open()
      await clickMerge()
      // The clock alone: the timer has not run, as on a page that was stuck.
      vi.advanceTimersByTime(3_000)
      await clickMerge()
      expect(merges()).toEqual([])
      expect(label()).toBe(ASKS)
      await clickMerge()
      expect(merges()).toHaveLength(1)
    })

    it('takes the first click back after three seconds, a press elsewhere, or with the menu', async () => {
      github({})
      const view = await open()
      vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] })
      try {
        await act(async () => mergeItem()?.click())
        expect(label()).toBe(ASKS)
        await act(async () => vi.advanceTimersByTime(3_000))
        expect(label()).toBe('Merge when ready')
      } finally {
        vi.useFakeTimers({ toFake: ['Date'] })
      }
      const trigger = view.querySelector<HTMLElement>(
        'button[aria-label="Actions for o/r#9"]',
      )
      const toggle = async () => {
        await act(async () => trigger?.click())
        await settle()
      }
      // A press elsewhere closes the menu too.
      const closes = [
        toggle,
        () =>
          act(async () => {
            view.dispatchEvent(new Event('pointerdown', { bubbles: true }))
          }),
      ]
      for (const close of closes) {
        await clickMerge()
        expect(label()).toBe(ASKS)
        await close()
        await settle()
        expect(mergeItem()).toBeUndefined()
        await toggle()
        expect(label()).toBe('Merge when ready')
      }
      expect(merges()).toEqual([])
    })

    it.each([
      [
        'a newer commit',
        { headRefOid: '2222222bbb' },
        'A newer commit, 2222222',
      ],
      ['another target branch', { baseRefName: 'next' }, 'It goes into next'],
      ['no answer', { headRefOid: '' }, 'did not say how it stands'],
    ])(
      'merges nothing after %s, says so and reads the list again',
      async (_, now, words) => {
        github({ now })
        const view = await open()
        await clickMerge()
        await clickMerge()
        expect(merges()).toEqual([])
        const alert = [...view.querySelectorAll('[role="alert"]')].map(
          (el) => el.textContent,
        )
        expect(alert.join()).toContain('#9')
        expect(alert.join()).toContain(words)
        expect(alert.join()).toContain('Nothing was merged.')
        expect(lists()).toHaveLength(2)
      },
    )

    it('merges nothing at once that was asked about for later, and asks anew', async () => {
      const hub = github({})
      const view = await open()
      await clickMerge()
      // The last check passes, and no list was read since.
      hub.listed = { mergeStateStatus: 'CLEAN' }
      await clickMerge()
      expect(merges()).toEqual([])
      expect(view.textContent).toContain('Nothing is missing any more')
      await settle()
      await act(async () =>
        view
          .querySelector<HTMLElement>('button[aria-label="Actions for o/r#9"]')
          ?.click(),
      )
      await clickMerge()
      expect(label()).toBe(sureLabel('merge', merging))
      await clickMerge()
      expect(merges()).toEqual([
        'pr merge 9 -R o/r --squash --match-head-commit c0ffee1234567890',
      ])
    })

    it('keeps the row and the reason when GitHub cannot be reached', async () => {
      const hub = github({})
      const view = await open()
      await clickMerge()
      hub.down = 'no network'
      await clickMerge()
      for (let i = 0; i < 4; i += 1) await settle()
      expect(lists()).toHaveLength(2)
      expect(view.textContent).toContain('Branch PR')
      expect(view.textContent).toContain('Checks unavailable')
      expect(view.textContent).toContain('GitHub did not say how it stands.')
    })

    it('takes no click about a row that could not be read again', async () => {
      const hub = github({
        listed: { autoMergeRequest: { enabledAt: 'x' } },
      })
      const view = await open()
      const toggle = async () => {
        await act(async () =>
          view
            .querySelector<HTMLElement>(
              'button[aria-label="Actions for o/r#9"]',
            )
            ?.click(),
        )
        await settle()
      }
      hub.down = 'HTTP 502'
      await reread()
      expect(mergeItem()?.textContent).toContain('GitHub gave no answer.')
      await clickMerge()
      await toggle()
      // Opened again, that one is read by itself.
      await toggle()
      expect(mergeItem()?.textContent).toContain('HTTP 502')
      await clickMerge()
      expect(merges()).toEqual([])
      await toggle()
      hub.down = undefined
      hub.now = { autoMergeRequest: null }
      await toggle()
      expect(mergeItem()?.getAttribute('aria-disabled')).toBeNull()
      expect(mergeItem()?.getAttribute('aria-checked')).toBe('false')
      // The list's next answer counts more than that read.
      await reread()
      expect(mergeItem()?.getAttribute('aria-checked')).toBe('true')
      // Also once the list gets no answer again.
      hub.down = 'HTTP 502'
      await reread()
      expect(mergeItem()?.getAttribute('aria-checked')).toBe('true')
      expect(mergeItem()?.textContent).toContain('GitHub gave no answer.')
    })

    it('shows that it is over when only the engine still answers', async () => {
      const hub = github({ listed: { autoMergeRequest: { enabledAt: 'x' } } })
      const shown = (state?: string) => ({
        items: parseContextItems({
          pull_requests: [
            {
              repo: 'o/r',
              number: 9,
              url: 'https://github.com/o/r/pull/9',
              title: 'The engine has another title',
              state,
              entry_id: 'e-9',
              source: 'created',
            },
          ],
        }),
      })
      const main = chat('main', { workingDir: '/work/repo' })
      const view = await render(main, shown('open'))
      const row = () =>
        view
          .querySelector('button[aria-label="Actions for o/r#9"]')
          ?.closest('.iii-ui-tree-item')?.textContent
      hub.down = 'no network'
      await reread()
      expect(row()).toMatch(/merge when ready.*open/)
      await render(main, { ...shown('merged'), rerender: true })
      expect(row()).toContain('merged')
      expect(row()).toContain('Branch PR')
      expect(row()).not.toMatch(/open|merge when ready|Checks unavailable/)
      // Then the engine gets no answer either.
      await render(main, { ...shown(), rerender: true })
      await reread()
      expect(row()).toContain('merged')
      expect(row()).not.toMatch(/open|merge when ready|Checks unavailable/)
    })

    it('believes the engine that it is merged, also over an answer that comes later', async () => {
      github({})
      const view = await render(chat('main', { workingDir: '/work/repo' }), {
        items: parseContextItems({
          pull_requests: [
            {
              repo: 'o/r',
              number: 9,
              url: 'https://github.com/o/r/pull/9',
              state: 'merged',
              entry_id: 'e-9',
              source: 'created',
            },
          ],
        }),
      })
      await reread()
      const row = view
        .querySelector('button[aria-label="Actions for o/r#9"]')
        ?.closest('.iii-ui-tree-item')?.textContent
      expect(row).toContain('Branch PR')
      expect(row).toContain('merged')
    })

    it('reads again on opening when the newest read failed, not the list', async () => {
      const hub = github({})
      const view = await open()
      const trigger = () =>
        view
          .querySelector<HTMLElement>('button[aria-label="Actions for o/r#9"]')
          ?.click()
      const toggle = async () => {
        await act(async () => trigger())
        await settle()
      }
      await toggle()
      hub.down = 'HTTP 502'
      await reread()
      // A list read that takes long begins, then a menu's own, which fails.
      const answerer = mocks.call.getMockImplementation()
      let release = () => {}
      const held = new Promise<void>((resolve) => {
        release = resolve
      })
      mocks.call.mockImplementation(async (fn: string, payload) => {
        if (payload?.args?.[1] !== 'list') return answerer?.(fn, payload)
        await held
        hub.down = undefined
        return answerer?.(fn, payload)
      })
      await reread()
      await toggle()
      expect(mergeItem()?.textContent).toContain('HTTP 502')
      await act(async () => release())
      for (let i = 0; i < 4; i += 1) await settle()
      expect(mergeItem()?.getAttribute('aria-disabled')).toBe('true')
      await toggle()
      await toggle()
      expect(mergeItem()?.getAttribute('aria-disabled')).toBeNull()
    })

    it('asks again when a push arrives between the two clicks', async () => {
      const hub = github({})
      await open()
      await clickMerge()
      hub.listed = { headRefOid: '2222222bbb' }
      await reread()
      expect(label()).toBe('Merge when ready')
      await clickMerge()
      expect(merges()).toEqual([])
      expect(mergeItem()?.textContent).toContain('Now at 2222222')
    })

    it('does not turn off what somebody else turned on since the question', async () => {
      const hub = github({})
      await open()
      await clickMerge()
      hub.listed = { autoMergeRequest: { enabledAt: 'x' } }
      await reread()
      expect(mergeItem()?.getAttribute('aria-checked')).toBe('true')
      await clickMerge()
      expect(merges()).toEqual([])
      // Nor does the rest of a double click, a slow one too, or a quick press.
      await press('Enter')
      readIt()
      await clickMerge(2)
      expect(merges()).toEqual([])
      // That was the yes. The next click is meant for what it says now.
      await clickMerge()
      expect(merges()).toEqual(['pr merge 9 -R o/r --disable-auto'])
    })

    describe('of the fourth pull request a chat names', () => {
      const named = [11, 12, 13, 14].map((number) => ({
        repo: 'o/r',
        number,
        url: `https://github.com/o/r/pull/${number}`,
        title: `Change ${number}`,
        // Without the github worker nobody has read it.
        state: undefined,
        entry_id: `e-${number}`,
        source: 'mentioned',
      }))
      const openFourth = async () => {
        const items = parseContextItems({ pull_requests: named })
        const view = await render(chat('main', { workingDir: '/work/repo' }), {
          items,
        })
        await act(async () =>
          [...view.querySelectorAll('button')]
            .find((el) => /^Show \d+ more$/.test(el.textContent ?? ''))
            ?.click(),
        )
        const trigger = view.querySelector<HTMLElement>(
          'button[aria-label="Actions for o/r#14"]',
        )
        const toggle = async () => {
          await act(async () => trigger?.click())
        }
        return { view, toggle }
      }
      const reads = () =>
        ghCalls().filter((call) => call.startsWith('pr view 14 '))

      it('reads it when its menu opens, and merges like the others', async () => {
        const hub = github({})
        const { view, toggle } = await openFourth()
        expect(reads()).toHaveLength(0)
        const before = ghCalls().length
        await toggle()
        await settle()
        expect(reads()).toHaveLength(1)
        expect(ghCalls()).toHaveLength(before + 1)
        await clickMerge()
        expect(label()).toBe(ASKS)
        expect(view.textContent).not.toContain('merge when ready')
        await clickMerge()
        expect(merges()).toEqual([
          'pr merge 14 -R o/r --auto --squash --match-head-commit c0ffee1234567890',
        ])
        // Opened again, it is read again, and the row says how it stands.
        hub.now = { autoMergeRequest: { enabledAt: 'x' } }
        await toggle()
        await settle()
        const row = view
          .querySelector('button[aria-label="Actions for o/r#14"]')
          ?.closest('.iii-ui-tree-item')
        expect(row?.textContent).toContain('merge when ready')
        // That answer is no reason to act once a newer read got none.
        hub.down = 'HTTP 502'
        await toggle()
        await settle()
        await toggle()
        await settle()
        expect(mergeItem()?.getAttribute('aria-disabled')).toBe('true')
        expect(mergeItem()?.textContent).toContain('HTTP 502')
      })

      it('is over once the engine says so, whatever was read before', async () => {
        github({ now: { autoMergeRequest: { enabledAt: 'x' } } })
        const { view, toggle } = await openFourth()
        await toggle()
        await settle()
        const row = () =>
          view
            .querySelector('button[aria-label="Actions for o/r#14"]')
            ?.closest('.iii-ui-tree-item')?.textContent
        expect(row()).toContain('merge when ready')
        await render(chat('main', { workingDir: '/work/repo' }), {
          items: parseContextItems({
            pull_requests: named.map((pr) =>
              pr.number === 14 ? { ...pr, state: 'merged' } : pr,
            ),
          }),
          rerender: true,
        })
        expect(row()).toContain('merged')
        expect(row()).not.toMatch(/open|merge when ready/)
      })

      it('says that it is being read, and why it could not be', async () => {
        const hub = github({})
        const { toggle } = await openFourth()
        hub.down = 'HTTP 502: Bad Gateway\nmore'
        const answer = mocks.call.getMockImplementation()
        let release = () => {}
        const held = new Promise<void>((resolve) => {
          release = resolve
        })
        mocks.call.mockImplementation(async (fn: string, payload) => {
          await held
          return answer?.(fn, payload)
        })
        await toggle()
        expect(mergeItem()?.textContent).toContain('reading…')
        await act(async () => release())
        await settle()
        expect(mergeItem()?.textContent).toContain('HTTP 502: Bad Gateway')
        expect(mergeItem()?.getAttribute('aria-disabled')).toBe('true')
        // Opened again, it is read again.
        hub.down = undefined
        await toggle()
        await settle()
        await toggle()
        await settle()
        expect(mergeItem()?.getAttribute('aria-disabled')).toBeNull()
      })
    })

    it.each(['Merge when ready', 'Convert to draft'])(
      'says that nobody knows when "%s" is cut off, and looks',
      async (name) => {
        github({ cutOff: true })
        const view = await open()
        if (name === 'Merge when ready') {
          await clickMerge()
          await clickMerge()
        } else await act(async () => item(name)?.click())
        await settle()
        expect(view.textContent).toContain('No answer from GitHub')
        expect(view.textContent).toContain(`#9: ${NO_ANSWER}`)
        expect(view.textContent).not.toMatch(/not changed|refused/)
        expect(lists()).toHaveLength(2)
      },
    )

    it("shows GitHub's refusal, and reads the list again", async () => {
      github({ refuses: 'Auto merge is not allowed for this repository' })
      const view = await open()
      await clickMerge()
      await clickMerge()
      expect(view.textContent).toContain(
        '#9: Auto merge is not allowed for this repository',
      )
      expect(lists()).toHaveLength(2)
    })

    it('turns it off with one click', async () => {
      github({ listed: { autoMergeRequest: { enabledAt: 'x' } } })
      await open()
      expect(mergeItem()?.getAttribute('aria-checked')).toBe('true')
      await clickMerge()
      expect(merges()).toEqual(['pr merge 9 -R o/r --disable-auto'])
    })

    it('cannot ask about a row nobody has read', async () => {
      github({ listed: { headRefOid: undefined }, now: { headRefOid: '' } })
      await open()
      await settle()
      expect(mergeItem()?.getAttribute('aria-disabled')).toBe('true')
      expect(mergeItem()?.textContent).toContain('did not say how it stands')
      await clickMerge()
      await clickMerge()
      expect(merges()).toEqual([])
    })

    it('dismisses a PR', async () => {
      await open()
      await act(async () => item('Dismiss')?.click())
      expect(mocks.dismiss).toHaveBeenCalledWith('o/r#9')
    })

    it('starts auto-fix from where the PR stands, without the github worker', async () => {
      mocks.call.mockImplementation((fn: string, payload) =>
        fn === 'shell::exec' && payload.command === 'gh'
          ? respond('github::exec', payload).then(
              (r) => (r as { value: unknown }).value,
            )
          : respond(fn, payload),
      )
      const view = await render(chat('main', { workingDir: '/work/repo' }), {
        githubAvailable: false,
      })
      const trigger = view.querySelector(
        'button[aria-label="Actions for o/r#9"]',
      ) as HTMLButtonElement
      await act(async () => {
        // A Base UI menu trigger opens on the click (jsdom has no pointer
        // type for the mousedown path).
        trigger.click()
      })
      expect(item('Auto-fix')?.getAttribute('data-disabled')).toBeNull()
      await act(async () => item('Auto-fix')?.click())
      await act(async () => {
        await new Promise((resolve) => setTimeout(resolve, 0))
      })
      // Failures already there count as news; old reviews do not.
      expect(mocks.autoFix).toHaveBeenCalledWith('o/r#9', {
        url: 'https://github.com/o/r/pull/9',
        failing: [],
        reviews: 1,
        conflict: false,
        reports: 0,
      })
    })

    it('shows auto-fix on from the session and turns it off', async () => {
      const view = await render(
        chat('main', {
          workingDir: '/work/repo',
          sessionMetadata: {
            context_autofix: {
              'o/r#9': {
                url: 'https://github.com/o/r/pull/9',
                failing: [],
                reviews: 0,
                conflict: false,
                reports: 0,
              },
            },
          },
        }),
      )
      const trigger = view.querySelector(
        'button[aria-label="Actions for o/r#9"]',
      ) as HTMLButtonElement
      await act(async () => {
        // A Base UI menu trigger opens on the click (jsdom has no pointer
        // type for the mousedown path).
        trigger.click()
      })
      expect(item('Auto-fix')?.getAttribute('aria-checked')).toBe('true')
      await act(async () => item('Auto-fix')?.click())
      expect(mocks.autoFix).toHaveBeenCalledWith('o/r#9', null)
    })

    it('offers to create a PR for a branch with work and none of its own', async () => {
      mocks.call.mockImplementation((fn: string, payload) =>
        fn === 'github::exec'
          ? Promise.resolve({
              value: { exit_code: 0, stdout: '[]', stderr: '' },
            })
          : respond(fn, payload),
      )
      const view = await render(chat('main', { workingDir: '/work/repo' }))
      const create = [...view.querySelectorAll('button')].find((el) =>
        el.textContent?.startsWith('Create pull request'),
      )
      expect(create).toBeDefined()
      act(() => create?.click())
      expect(mocks.askAgent).toHaveBeenCalledWith(
        expect.stringContaining('open a pull request'),
        false,
      )
    })

    it('offers no PR creation when the branch could not be read', async () => {
      mocks.call.mockImplementation((fn: string, payload) =>
        fn === 'github::exec'
          ? Promise.resolve({
              value: { exit_code: 4, stdout: '', stderr: 'gh auth login' },
            })
          : respond(fn, payload),
      )
      const view = await render(chat('main', { workingDir: '/work/repo' }))
      expect(view.textContent).not.toContain('Create pull request')
    })

    it('offers no PR creation while the branch has an open one', async () => {
      const view = await render(chat('main', { workingDir: '/work/repo' }))
      expect(view.textContent).not.toContain('Create pull request')
    })
  })

  describe('tickets', () => {
    const worked: Message[] = [
      {
        id: 'f1',
        role: 'function-call',
        functionId: 'kanban::ticket::move',
        input: { id: 'KAN-141', status: 'in_review' },
        output: { key: 'KAN-141' },
        createdAt: Date.now() - 12 * 60_000,
      },
      say('Done with KAN-141; KAN-117 stays as is, and UTF-8 is fine.'),
    ]

    it('lists worked tickets first and opens one in a Kanban pane', async () => {
      const view = await render(chat('main', { messages: worked }), {
        kanbanAvailable: true,
      })
      const section = view.querySelector('section[aria-label="Tickets"]')
      expect(section?.textContent).toContain('Filters by label')
      expect(section?.textContent).toContain('moved here 12m ago')
      expect(section?.textContent).toContain('mentioned')
      expect(section?.textContent).not.toContain('UTF-8')
      const rows = [
        ...(section?.querySelectorAll('button[aria-label^="Open"]') ?? []),
      ]
      expect(rows.map((row) => row.getAttribute('aria-label'))).toEqual([
        'Open KAN-141 Filters by label in a new panel (In review, high priority)',
        'Open KAN-117 Empty board in a new panel (Done)',
      ])
      expect(
        section?.querySelector('[aria-label="High priority"]'),
      ).not.toBeNull()
      act(() => (rows[0] as HTMLButtonElement).click())
      expect(mocks.requestPanelOpen).toHaveBeenCalledWith({
        pageId: 'kanban-ticket',
        context: { id: 'KAN-141' },
      })
    })

    it("takes in the tickets of this chat's agents, not of forks", async () => {
      const view = await render(chat('main'), {
        kanbanAvailable: true,
        conversations: [
          chat('agent', { parentId: 'main', title: 'KAN-117' }),
          chat('fork', { forkedFrom: 'main' }),
          chat('its agent', { parentId: 'fork', title: 'KAN-141' }),
          // A fork copies who started its source.
          chat('fork of the agent', {
            parentId: 'main',
            forkedFrom: 'agent',
            title: 'KAN-141',
          }),
        ],
      })
      const section = view.querySelector('section[aria-label="Tickets"]')
      expect(section?.textContent).toContain('Empty board')
      expect(section?.textContent).not.toContain('Filters by label')
    })

    it('shows nothing without the kanban worker or a ticket the board knows', async () => {
      let view = await render(chat('main', { messages: worked }))
      expect(view.querySelector('section[aria-label="Tickets"]')).toBeNull()
      act(() => root?.unmount())
      container?.remove()
      view = await render(
        chat('main', { messages: [say('UTF-8 and ISO-8601')] }),
        {
          kanbanAvailable: true,
        },
      )
      expect(view.querySelector('section[aria-label="Tickets"]')).toBeNull()
    })

    it('holds a skeleton while the board is read, only for a kanban call', async () => {
      mocks.call.mockImplementation((fn: string, payload) =>
        fn.startsWith('kanban::')
          ? new Promise(() => {})
          : respond(fn, payload),
      )
      let view = await render(chat('main', { messages: worked }), {
        kanbanAvailable: true,
      })
      expect(
        view.querySelector('section[aria-label="Tickets"] [aria-hidden]'),
      ).not.toBeNull()
      act(() => root?.unmount())
      container?.remove()
      view = await render(chat('main', { messages: [say('see KAN-117')] }), {
        kanbanAvailable: true,
      })
      expect(view.querySelector('section[aria-label="Tickets"]')).toBeNull()
    })
  })

  describe('checklists', () => {
    // Newest first, as the read hands them over.
    const lists = (n: number): FinishedChecklist[] =>
      Array.from({ length: n }, (_, i) => ({
        finishedAt: Date.now() - i * 60_000,
        items:
          i === 0
            ? [
                { label: 'Redraw grids', status: 'completed', group: 'Rework' },
                {
                  label: 'Run the build',
                  status: 'completed',
                  group: 'Verify',
                  detail: '212 tests pass',
                },
              ]
            : [{ label: `List ${i + 1}`, status: 'completed' }],
      }))
    const section = (view: HTMLElement) =>
      view.querySelector('section[aria-label="Checklists"]') as HTMLElement
    // A list's row: a fold button with a second line (`N steps · when`).
    const rows = (view: HTMLElement) =>
      [...section(view).querySelectorAll('button[aria-expanded]')].filter((b) =>
        / steps? · /.test(b.textContent ?? ''),
      ) as HTMLButtonElement[]

    it('is left out with no finished list', async () => {
      const view = await render(chat('main'), { finishedChecklists: [] })
      expect(section(view)).toBeNull()
    })

    it('lists the finished lists newest first, the newest unfolded', async () => {
      const view = await render(chat('main'), {
        finishedChecklists: lists(3),
      })
      const header = section(view).querySelector(
        'button[aria-expanded]',
      ) as HTMLButtonElement
      expect(header.textContent).toBe('Checklists3')
      const found = rows(view)
      expect(found.map((b) => b.textContent)).toEqual([
        'Rework · Verify2 steps · just now',
        'List 21 step · 1m ago',
        'List 31 step · 2m ago',
      ])
      expect(found.map((b) => b.getAttribute('aria-expanded'))).toEqual([
        'true',
        'false',
        'false',
      ])
      // Only the newest list's steps are out, with every detail.
      expect(
        [...section(view).querySelectorAll('li')].map((li) => li.textContent),
      ).toEqual([
        'CompletedRedraw grids',
        'CompletedRun the build212 tests pass',
      ])
      expect(section(view).textContent).toContain('1/1')
    })

    it('folds and unfolds a list with its row', async () => {
      const view = await render(chat('main'), {
        finishedChecklists: lists(2),
      })
      act(() => rows(view)[0]?.click())
      expect(rows(view)[0]?.getAttribute('aria-expanded')).toBe('false')
      expect(section(view).textContent).not.toContain('Redraw grids')
      act(() => rows(view)[1]?.click())
      expect(rows(view)[1]?.getAttribute('aria-expanded')).toBe('true')
      expect(section(view).querySelectorAll('li')).toHaveLength(1)
      act(() => rows(view)[0]?.click())
      expect(section(view).textContent).toContain('Redraw grids')
    })

    it('shows five lists and keeps the rest behind Show more', async () => {
      const view = await render(chat('main'), {
        finishedChecklists: lists(7),
      })
      expect(rows(view)).toHaveLength(5)
      expect(view.textContent).not.toContain('List 6')
      act(() => byText('Show 2 more')?.click())
      expect(rows(view)).toHaveLength(7)
      expect(view.textContent).toContain('List 6')
    })

    it('names the newest list when folded', async () => {
      const view = await render(chat('main'), {
        finishedChecklists: lists(2),
      })
      const header = section(view).querySelector(
        'button[aria-expanded]',
      ) as HTMLButtonElement
      act(() => header.click())
      expect(header.getAttribute('aria-expanded')).toBe('false')
      expect(header.textContent).toBe('ChecklistsRework · Verify2')
    })

    it('comes first in a stored order that predates it', async () => {
      window.localStorage.setItem(
        'iii-context-order',
        JSON.stringify(['project', 'tracking']),
      )
      const view = await render(chat('main'), {
        finishedChecklists: lists(1),
      })
      expect(
        [...view.querySelectorAll('section[data-reorder-item]')].map((el) =>
          el.getAttribute('aria-label'),
        ),
      ).toEqual(['Checklists', 'Project', 'Tracking'])
    })

    it('counts toward the pane and gets its phone chip', async () => {
      const view = await render(chat('main'), {
        finishedChecklists: lists(2),
        phone: true,
      })
      expect(view.textContent).not.toContain('Nothing gathered yet')
      const chips = [...view.querySelectorAll('[role="toolbar"] button')].map(
        (b) => b.textContent,
      )
      expect(chips).toEqual(['All', 'Lists2'])
    })

    it('falls back to All when the pressed chip’s section empties', async () => {
      const main = chat('main', {
        messages: [say('see https://example.com/a')],
      })
      const view = await render(main, {
        finishedChecklists: lists(1),
        phone: true,
      })
      const toolbar = () =>
        view.querySelector('[role="toolbar"]') as HTMLElement
      act(() =>
        (
          toolbar().querySelector(
            '[data-context-chip="checklists"]',
          ) as HTMLButtonElement
        ).click(),
      )
      expect(toolbar().dataset.contextFilter).toBe('checklists')
      expect(view.querySelector('section[aria-label="Links"]')).toBeNull()
      // Another chat: its lists are not read yet.
      await render(main, {
        finishedChecklists: [],
        phone: true,
        rerender: true,
      })
      expect(toolbar().dataset.contextFilter).toBe('all')
      expect(view.querySelector('section[aria-label="Links"]')).not.toBeNull()
    })
  })

  it('says so when the chat has no folder', async () => {
    const view = await render(chat('main'))
    expect(view.textContent).toContain('No folder')
    expect(mocks.call).toHaveBeenCalledExactlyOnceWith('ade::context::list', {
      session_id: 'main',
    })
  })
})

describe('the folder in the Project section', () => {
  const choice = (extra: Partial<ChatFolderChoice> = {}): ChatFolderChoice => ({
    controls: <button type="button">switch branch</button>,
    ...extra,
  })
  /** All that was due by then, by the test's clock and not the machine's. */
  const settle = () => act(async () => vi.advanceTimersByTimeAsync(400))
  const openFolderMenu = async () => {
    act(() =>
      container
        ?.querySelector<HTMLElement>('[aria-label^="Folder /work/repo"]')
        ?.click(),
    )
    await settle()
  }
  const item = (label: string) =>
    [...document.querySelectorAll<HTMLElement>('[role^="menuitem"]')].find(
      (el) => el.textContent?.includes(label),
    )

  beforeEach(() => vi.useFakeTimers())
  afterEach(() => vi.useRealTimers())

  // A chat keeps the folder it was started in.
  it('names it, and offers no other one', async () => {
    const view = await render(chat('main', { workingDir: '/work/repo' }), {
      folder: choice(),
    })
    const project = view.querySelector('[aria-label="Project"]')
    expect(project?.textContent).toContain('repo')
    await openFolderMenu()
    expect(
      document.querySelectorAll('[role^="menuitem"]').length,
    ).toBeGreaterThan(0)
    expect(item('Change folder')).toBeUndefined()
    expect(document.querySelector('[aria-label="Choose a folder"]')).toBeNull()
  })

  // Nothing was chosen there yet, so this isn't changing it.
  it('offers one, once, to a chat that was started without', async () => {
    const onChange = vi.fn()
    const picker = { value: null, onChange, disabled: false }
    const view = await render(chat('main'), { folder: choice({ picker }) })
    expect(view.textContent).toContain('No folder')
    act(() => byText('Choose a folder')?.click())
    await settle()
    act(() =>
      document
        .querySelector<HTMLElement>('button[title="/work/other"]')
        ?.click(),
    )
    await settle()
    expect(onChange).toHaveBeenCalledExactlyOnceWith('/work/other')
  })

  it('says so where none can be chosen', async () => {
    const view = await render(chat('main'), { folder: choice() })
    expect(view.textContent).toContain('This chat works without one.')
    expect(byText('Choose a folder')).toBeUndefined()
  })

  it("shows the workers' controls at the branch", async () => {
    const view = await render(chat('main', { workingDir: '/work/repo' }), {
      folder: choice(),
    })
    const project = view.querySelector('[aria-label="Project"]')
    expect(project?.textContent).toContain('switch branch')
  })

  // Prevents: a worktree that is made while a phone shows only its links, and
  // a chat that never moves there.
  it("keeps the workers' controls behind a phone's filter", async () => {
    const main = chat('main', {
      workingDir: '/work/repo',
      messages: [say('see https://example.com/a')],
    })
    const view = await render(main, { folder: choice(), phone: true })
    const project = view.querySelector('[aria-label="Project"]')
    expect(project?.closest('[hidden]')).toBeNull()
    act(() =>
      view.querySelector<HTMLElement>('[data-context-chip="links"]')?.click(),
    )
    expect(view.querySelector('section[aria-label="Links"]')).not.toBeNull()
    expect(project?.isConnected).toBe(true)
    expect(project?.textContent).toContain('switch branch')
    expect(project?.closest('[hidden]')).not.toBeNull()
  })
})
