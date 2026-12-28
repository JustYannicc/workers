// @vitest-environment jsdom
import { act, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { RunStatus, RunSummary } from './security-scan-data'

type Run = Pick<
  RunSummary,
  'run_id' | 'status' | 'repository' | 'target_sha' | 'mode' | 'attempt' | 'finding_count' | 'created_at' | 'updated_at'
>
let runs: Run[]
let state: { loading: boolean; listError: string | null }

vi.mock('./useSecurityRunsLive', () => ({
  useSecurityRunsLive: (_: unknown, filters: { status: string }) => ({
    runs: filters.status ? runs.filter((run) => run.status === filters.status) : runs,
    totalRuns: runs.length,
    statusCounts: {},
    detail: null,
    ...state,
  }),
}))
vi.mock('./useSecurityReconciliation', () => ({ useSecurityReconciliation: () => ({}) }))
vi.mock('./useSecurityActions', () => ({ useSecurityActions: () => ({}) }))
vi.mock('./useFollowAnalysisChat', () => ({ useFollowAnalysisChat: () => {} }))
vi.mock('./ScanRequestForm', () => ({ ScanRequestForm: () => null }))
vi.mock('./SecurityRunDetail', () => ({
  SecurityRunDetail: ({ summary, backButtonRef }: { summary: Run; backButtonRef: React.Ref<HTMLButtonElement> }) => (
    <button type="button" ref={backButtonRef} data-open={summary.run_id} />
  ),
}))
vi.mock('./security-scan-data', async (load) => ({
  ...(await load<object>()),
  listAnalysisConversations: async () => [],
  ensureAnalysisConversation: async () => null,
}))
vi.mock('@iii-dev/console-ui/hooks', async (load) => ({
  ...(await load<object>()),
  useContainerNarrow: () => ({ ref: () => {}, narrow }),
}))
vi.mock('@iii-dev/console-ui', () => {
  const Plain = ({ children }: { children?: ReactNode }) => <div>{children}</div>
  return new Proxy(
    { uiClasses: new Proxy({}, { get: () => '' }) },
    {
      has: () => true,
      get: (known, name) => (name === 'then' ? undefined : (Reflect.get(known, name) ?? Plain)),
    },
  )
})

const { SecurityScanPage } = await import('./index')
let narrow: boolean
let root: Root | undefined
const run = (run_id: string, status: RunStatus = 'completed'): Run => ({
  run_id,
  status,
  repository: 'iii',
  target_sha: 'a'.repeat(40),
  mode: 'scan',
  attempt: 1,
  finding_count: 0,
  updated_at: 1,
  created_at: 1,
})
const left = (runId: string | null, more: object = {}) =>
  window.localStorage.setItem('security-scan:one:view', JSON.stringify({ runId, ...more }))
const shown = () => document.querySelector<HTMLElement>('[data-open]')?.dataset.open ?? null
const kept = () => JSON.parse(window.localStorage.getItem('security-scan:one:view') ?? 'null')
const render = () =>
  act(async () => root?.render(<SecurityScanPage host={{ iii: {} } as never} paneId="one" key="page" />))
async function open() {
  await act(async () => root?.unmount())
  root = createRoot(document.body.appendChild(document.createElement('div')))
  await render()
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  window.localStorage.clear()
  runs = [run('new'), run('old', 'failed')]
  state = { loading: false, listError: null }
  narrow = false
})
afterEach(async () => {
  await act(async () => root?.unmount())
  root = undefined
  document.body.replaceChildren()
  vi.unstubAllGlobals()
})

it('comes back to the run that was open, and to the filter', async () => {
  left('old', { filters: { repository: 'iii', status: 'failed' } })
  await open()
  expect(shown()).toBe('old')
  expect(kept()).toEqual({ filters: { repository: 'iii', status: 'failed' }, runId: 'old', detailOpen: false })
})

it('doesn’t keep the newest run, which it shows by itself', async () => {
  await open()
  expect(shown()).toBe('new')
  expect(kept().runId).toBeNull()
})

it('keeps the run while the list is on its way, and when it fails', async () => {
  left('old')
  const all = runs
  runs = []
  state = { loading: true, listError: null }
  await open()
  state = { loading: false, listError: 'engine is away' }
  await render()
  expect(kept().runId).toBe('old')
  runs = all
  state = { loading: false, listError: null }
  await render()
  expect(shown()).toBe('old')
})

it('shows the newest run when the one it was left with is gone', async () => {
  left('gone')
  await open()
  expect(shown()).toBe('new')
  expect(kept().runId).toBeNull()
})

it('leaves the focus where it is when it comes back in a narrow pane', async () => {
  const chat = document.body.appendChild(document.createElement('textarea'))
  chat.focus()
  narrow = true
  for (const runId of ['old', 'gone']) {
    left(runId, { detailOpen: true })
    await open()
    await act(async () => new Promise((done) => setTimeout(done, 50)))
    expect(document.activeElement).toBe(chat)
  }
})
