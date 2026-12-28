// @vitest-environment jsdom
import { act, type ComponentProps, type ReactNode, useEffect } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { claudeCodePermissions } from '@/lib/chat-permissions'
import { Composer } from '../Composer'
import { RichComposerFromProps } from './tiptap/like-classic/props.fixture'

/**
 * A new chat has where it works in one quiet row under the box; the headline
 * has its folder. Everywhere else both stand on top of the box, if at all. Both
 * message boxes have it, and share it.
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
let phone = false
beforeEach(() => {
  phone = false
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('matchMedia', (query: string) => ({
    // The phone's layout asks for the most a pane may be wide.
    matches: phone && query.includes('max-width'),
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

type Props = ComponentProps<typeof RichComposerFromProps>
let Box: (props: Props) => ReactNode
const show = (props: Partial<Props>) =>
  act(async () =>
    root.render(
      <TooltipProvider>
        <Box
          model="anthropic::claude-sonnet-5-5"
          modelOptions={[]}
          permissionMode="manual"
          showPermissionMode
          permissionNote={null}
          thinkingLevel="default"
          externalInput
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

describe.each([
  [
    'the new box',
    RichComposerFromProps,
    'Ask anything. @ files, $ skills, / commands',
  ],
  [
    "iii's own box",
    Composer as typeof RichComposerFromProps,
    'Ask anything. @ files, / commands',
  ],
])('%s', (_, box, hint) => {
  beforeEach(() => {
    Box = box
  })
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

  it('lets a new chat have a worktree of its own, and then no branch of the folder', async () => {
    const set = vi.fn()
    const ownWorktree = { on: false, set, fromRemote: true }
    const choice = () =>
      row()?.querySelector<HTMLElement>('[data-new-chat-worktree]')
    await show({ ownWorktree })
    expect(choice()?.textContent).toContain('Current checkout')
    const branch = document.querySelector('[data-branch]')
    expect(branch?.closest('.hidden')).toBeNull()
    await show({ ownWorktree: { ...ownWorktree, on: true } })
    expect(choice()?.textContent).toContain('New worktree')
    expect(document.querySelector('[data-branch]')).toBe(branch)
    expect(branch?.closest('.hidden')).not.toBeNull()
    expect(gone).not.toHaveBeenCalled()
    await show({})
    expect(choice()).toBeNull()
  })

  // Prevents: a worktree that can't be made, asked for again with every send.
  it('keeps the choice when the first message came back', async () => {
    const ownWorktree = { on: true, set: vi.fn(), fromRemote: true }
    await show({ ownWorktree })
    const choice = document.querySelector('[data-new-chat-worktree]')
    await show({ ownWorktree, showSuggestions: false })
    expect(strip()?.contains(choice)).toBe(true)
    expect(choice?.textContent).toContain('New worktree')
    const branch = document.querySelector('[data-branch]')
    expect(branch?.closest('.hidden')).not.toBeNull()
    await show({
      ownWorktree: { ...ownWorktree, on: false },
      showSuggestions: false,
    })
    expect(branch?.closest('.hidden')).toBeNull()
    expect(gone).not.toHaveBeenCalled()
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

  // Prevents: a branch to choose in a folder that isn't there any more, and a
  // row that stays while the first message is on its way.
  it('is out of sight, still mounted, while the folder is not to be chosen', async () => {
    await show({})
    const branch = document.querySelector('[data-branch]')
    await show({ folderRow: false })
    expect(row()).toBeNull()
    expect(strip()).toBeNull()
    expect(permissions(card())).toBe(1)
    expect(branch?.isConnected).toBe(true)
    expect(branch?.closest('.hidden')).not.toBeNull()
    expect(gone).not.toHaveBeenCalled()
  })

  it('asks for anything, unless the agent has an example of its own', async () => {
    const idlePlaceholder = 'Write a test'
    const says = () => document.body.innerHTML
    await show({ idlePlaceholder })
    expect(says()).toContain(hint)
    await show({ idlePlaceholder, agentExample: true })
    expect(says()).not.toContain('Ask anything.')
    expect(says()).toContain(idlePlaceholder)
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
      // jsdom draws both of iii's own toolbars, a phone's and a desktop's.
      document.activeElement?.matches(
        '[data-chat-options-trigger], [aria-label="attach files, model and settings"]',
      ),
    ).toBe(true)
  })

  it('says the permissions in words on a phone too, once', async () => {
    phone = true
    // Folded, a plain "Manual" is not said in the box; this one is.
    const permissionMode = 'auto' as const
    await show({ permissionMode })
    const button = row()?.querySelector('[data-permission-button]')
    expect(button?.textContent).toBe('Auto')
    expect(document.querySelectorAll('[data-permission-button]')).toHaveLength(
      1,
    )
    await show({ permissionMode, showSuggestions: false, folderRow: false })
    const inBox = document.querySelectorAll('[data-permission-button]')
    expect(inBox).toHaveLength(1)
    expect(card()?.contains(inBox[0])).toBe(true)
    expect(inBox[0].textContent).toBe('')
  })
})
