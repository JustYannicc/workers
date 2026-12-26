// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'

const engine = vi.hoisted(() => ({
  call: vi.fn<(id: string, payload: { path: string }) => Promise<unknown>>(),
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({ call: engine.call }),
}))
vi.mock('@/hooks/use-chat-projects', () => ({
  getChatProjectsState: () => ({
    projects: [
      { folders: ['/w/acme', '/w/acme/api'] },
      { folders: ['/notes'] },
    ],
  }),
}))

import { WorktreeListRow } from './WorktreeListRow'

const GB = 1024 ** 3
let usage: Record<string, unknown>
let root: Root
let host: HTMLDivElement
beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  usage = {
    frees_bytes: 2 * GB,
    linked_bytes: 0,
    at_most: false,
    complete: true,
  }
  engine.call.mockReset().mockImplementation(async (id, { path }) => {
    if (id === 'shell::worktree::usage') return usage
    if (id === 'shell::worktree::remove') return { path }
    if (path === '/notes')
      throw { code: 'S223', message: '/notes is not in a git repository' }
    return {
      worktrees: [
        { path: '/w/acme.new', branch: 'new', last_used_at: 2_000 },
        { path: '/w/acme.old', branch: 'old', last_used_at: 1_000 },
        { path: '/w/acme.gone', last_used_at: 3_000, folder_gone: true },
      ],
    }
  })
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
  await act(async () =>
    root.render(
      <TooltipProvider>
        <WorktreeListRow />
      </TooltipProvider>,
    ),
  )
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  vi.unstubAllGlobals()
})
// The dialog's buttons come last.
const press = (name: string) =>
  act(async () =>
    [...document.querySelectorAll<HTMLElement>('button')]
      .filter((b) => (b.getAttribute('aria-label') ?? b.textContent) === name)
      .at(-1)
      ?.click(),
  )
const rows = () =>
  [...host.querySelectorAll('[data-worktree]')].map((row) => row.textContent)

it('looks only when asked, and shows each once with what it takes', async () => {
  expect(engine.call).not.toHaveBeenCalled()
  usage = {
    frees_bytes: GB / 2,
    linked_bytes: GB,
    at_most: true,
    complete: true,
  }
  await press('Show')
  expect(rows()).toHaveLength(3)
  // The longest unused first.
  expect(rows()[0]).toContain('acme.old')
  expect(rows()[0]).toContain(
    'takes up to 512 MB, 1.0 GB shared with a package store',
  )
  expect(rows()[2]).toContain('its folder is gone')
  const looked = engine.call.mock.calls.filter(([id]) => id.endsWith('usage'))
  expect(looked).toHaveLength(2)
  await press('Hide')
  expect(rows()).toEqual([])
})

it('removes one after a yes, and says why another stays', async () => {
  await press('Show')
  await press('Remove acme.old')
  await press('Cancel')
  expect(rows()).toHaveLength(3)
  await press('Remove acme.old')
  await press('Remove')
  expect(rows()).toHaveLength(2)

  engine.call.mockRejectedValueOnce({
    code: 'S224',
    message: '/w/acme.new stays: it has ignored files, such as .env',
  })
  await press('Remove acme.new')
  await press('Remove')
  expect(rows()).toHaveLength(2)
  expect(
    host.querySelector('[data-worktree] [role="alert"]')?.textContent,
  ).toBe('stays: it has ignored files, such as .env')
})

it('says so when the worktrees cannot be read', async () => {
  engine.call.mockRejectedValue(new Error('no answer'))
  await press('Show')
  expect(host.querySelector('[role="alert"]')?.textContent).toContain(
    'no answer',
  )
})
