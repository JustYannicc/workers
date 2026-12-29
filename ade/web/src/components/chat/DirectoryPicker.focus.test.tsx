// @vitest-environment jsdom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { DirectoryPicker } from './DirectoryPicker'

vi.mock('@/lib/backend/folders', () => ({
  listSavedFolders: vi.fn(async () => [
    { path: '/work/shop', name: 'shop', last_used_at: 1 },
  ]),
  upsertSavedFolder: vi.fn(async (path: string) => ({
    path,
    name: 'shop',
    last_used_at: 2,
  })),
  deleteSavedFolder: vi.fn(),
}))
vi.mock('@/lib/working-dir', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  validateWorkspaceDir: vi.fn(async (path: string) => ({ ok: true, path })),
}))
vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
vi.stubGlobal('matchMedia', () => ({
  matches: false,
  addEventListener: () => {},
  removeEventListener: () => {},
}))

it('gives the focus back to its button once a folder is picked', async () => {
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  const onChange = vi.fn()
  await act(async () =>
    root.render(
      <TooltipProvider>
        <DirectoryPicker
          value={null}
          onChange={onChange}
          triggerAppearance="inline"
        />
      </TooltipProvider>,
    ),
  )
  const trigger = host.querySelector('button')
  await act(async () => trigger?.click())
  const row = document.querySelector<HTMLButtonElement>(
    'button[title="/work/shop"]',
  )
  row?.focus()
  await act(async () => row?.click())
  expect(onChange).toHaveBeenCalledWith('/work/shop')
  expect(document.activeElement).toBe(trigger)
  await act(async () => root.unmount())
  host.remove()
})

it('leads a new chat to "Add project" in place of the folder dialog', async () => {
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  const onAddProject = vi.fn()
  await act(async () =>
    root.render(
      <TooltipProvider>
        <DirectoryPicker
          value={null}
          onChange={vi.fn()}
          triggerAppearance="inline"
          noProject={{ selected: false, onSelect: vi.fn(), onAddProject }}
        />
      </TooltipProvider>,
    ),
  )
  await act(async () => host.querySelector('button')?.click())
  const add = Array.from(document.querySelectorAll('button')).filter((button) =>
    /^Add (project|folder)$/.test(button.textContent?.trim() ?? ''),
  )
  expect(add.map((button) => button.textContent?.trim())).toEqual([
    'Add project',
  ])
  await act(async () => add[0].click())
  expect(onAddProject).toHaveBeenCalledOnce()
  expect(document.querySelector('[role="dialog"]')).toBeNull()
  await act(async () => root.unmount())
  host.remove()
})
