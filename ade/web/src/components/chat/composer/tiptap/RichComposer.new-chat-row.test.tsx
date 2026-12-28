// @vitest-environment jsdom
import { act, type ComponentProps, useEffect } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { claudeCodePermissions } from '@/lib/chat-permissions'
import { RichComposerFromProps } from './like-classic/props.fixture'

/**
 * A new chat has where it works in one quiet row under the box; the headline
 * has its folder. Everywhere else both stand on top of the box, if at all.
 */

vi.mock('@/lib/iii-client', () => ({
  // Never answers, so what a test puts in place stands.
  getIiiClient: () => new Promise(() => {}),
}))

const gone = vi.fn()
function Branch() {
  useEffect(() => () => gone(), [])
  return (
    <button type="button" data-branch="">
      main
    </button>
  )
}

let root: Root
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  // A desktop: no layout query matches.
  vi.stubGlobal('matchMedia', (query: string) => ({
    matches: false,
    media: query,
    addEventListener: () => {},
    removeEventListener: () => {},
  }))
  // ProseMirror measures the caret; jsdom has no layout.
  const nowhere = new DOMRect()
  for (const prototype of [Range.prototype, Element.prototype]) {
    Object.assign(prototype, {
      getClientRects: () => [nowhere],
      getBoundingClientRect: () => nowhere,
    })
  }
  gone.mockClear()
  root = createRoot(document.body.appendChild(document.createElement('div')))
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

const show = (props: Partial<ComponentProps<typeof RichComposerFromProps>>) =>
  act(async () =>
    root.render(
      <TooltipProvider>
        <RichComposerFromProps
          model="anthropic::claude-sonnet-5-5"
          modelOptions={[]}
          permissionMode="manual"
          permissionNote={null}
          thinkingLevel="default"
          showSuggestions
          renderSuggestions={() => null}
          showWorkingDir
          workingDir="/work/shop"
          projectControls={<Branch />}
          onModelChange={vi.fn()}
          onThinkingLevelChange={vi.fn()}
          onPermissionModeChange={vi.fn()}
          onWorkingDirChange={vi.fn()}
          onSubmit={vi.fn()}
          {...props}
        />
      </TooltipProvider>,
    ),
  )
const row = () => document.querySelector<HTMLElement>('.composer-context-row')
const strip = () => document.querySelector<HTMLElement>('.composer-tray')
const card = () => document.querySelector<HTMLElement>('.composer-card')
const permissions = (within: Element | null) =>
  within?.querySelectorAll('[data-fold^="permission"]').length

it('stands under the box, with the branch and the permissions', async () => {
  await show({})
  const under = row()
  if (!under || !card()) throw new Error('no row')
  expect(
    (card() as HTMLElement).compareDocumentPosition(under) &
      Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  expect(strip()).toBeNull()
  expect(under.querySelector('[data-branch]')).not.toBeNull()
  expect(under.textContent).toContain('Manual')
  // Its folder is the headline's, and the permissions are in one place only.
  expect(under.querySelector('.hidden')?.textContent).toContain('shop')
  expect(permissions(under)).toBe(1)
  expect(permissions(card())).toBe(0)
})

it('says what holds in a chat whose agent decides itself', async () => {
  const note = claudeCodePermissions(null, true)
  await show({ permissionNote: note })
  expect(row()?.textContent).toContain(note?.label)
})

it('has the permissions without a folder to choose, too', async () => {
  await show({ showWorkingDir: false, workingDir: null })
  expect(row()?.textContent).toContain('Manual')
  expect(row()?.querySelector('[data-branch]')).toBeNull()
})

it("says that the folder can't be reached", async () => {
  await show({ workingDirError: "This folder can't be reached." })
  expect(row()?.querySelector('[role="status"]')?.textContent).toBe(
    "This folder can't be reached.",
  )
})

// Prevents: a worktree that is made for a chat that never moves there.
it("keeps a worker's control at work once the chat has started", async () => {
  await show({})
  const branch = document.querySelector('[data-branch]')
  await show({ showSuggestions: false, folderRow: false })
  expect(row()).toBeNull()
  expect(strip()).toBeNull()
  expect(document.querySelector('[data-branch]')).toBe(branch)
  expect(branch?.closest('.hidden')).not.toBeNull()
  expect(permissions(card())).toBe(1)
  // Its first message was refused: both are back, on top of the box.
  await show({ showSuggestions: false })
  expect(strip()?.contains(branch)).toBe(true)
  expect(branch?.closest('.hidden')).toBeNull()
  expect(strip()?.textContent).toContain('shop')
  expect(gone).not.toHaveBeenCalled()
})

it('asks for anything, unless the agent has an example of its own', async () => {
  const hint = () =>
    document
      .querySelector('[data-placeholder]')
      ?.getAttribute('data-placeholder')
  await show({ idlePlaceholder: 'Send a message…' })
  expect(hint()).toBe('Ask anything. @ files, $ skills, / commands')
  await show({ idlePlaceholder: 'Send a message…', showSuggestions: false })
  expect(hint()).toBe('Send a message…')
})

it('leads the palette to the headline for the folder, to the row for the branch', async () => {
  const openInHeadline = vi.fn()
  await show({ openInHeadline, folderRequest: undefined })
  await show({ openInHeadline, folderRequest: { seq: 1, part: 'folder' } })
  expect(openInHeadline).toHaveBeenCalledOnce()
  await show({ openInHeadline, folderRequest: { seq: 2, part: 'branch' } })
  await act(() => new Promise((resolve) => requestAnimationFrame(resolve)))
  expect(openInHeadline).toHaveBeenCalledOnce()
  expect(document.activeElement?.hasAttribute('data-branch')).toBe(true)
})

it('hands the focus on when the permissions move into the box', async () => {
  await show({})
  const button = row()?.querySelector<HTMLElement>(
    '[data-new-chat-permissions] button',
  )
  await act(async () => button?.focus())
  expect(document.activeElement).toBe(button)
  await show({ showSuggestions: false, folderRow: false })
  await act(() => new Promise((resolve) => requestAnimationFrame(resolve)))
  expect(
    document.activeElement?.hasAttribute('data-chat-options-trigger'),
  ).toBe(true)
})
