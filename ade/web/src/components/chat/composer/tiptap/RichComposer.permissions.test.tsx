// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import {
  claudeCodePermissions,
  NO_APPROVAL_WORKER,
  type PermissionNote,
} from '@/lib/chat-permissions'
import { RichComposerFromProps } from './like-classic/props.fixture'

/** What really holds stands where the mode would, never beside it. */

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
  root = createRoot(document.body.appendChild(document.createElement('div')))
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

const folds = async (permissionNote: PermissionNote | null) => {
  await act(async () =>
    root.render(
      <TooltipProvider>
        <RichComposerFromProps
          model="anthropic::claude-sonnet-5-5"
          modelOptions={[]}
          permissionMode="manual"
          permissionNote={permissionNote}
          thinkingLevel="default"
          onModelChange={vi.fn()}
          onThinkingLevelChange={vi.fn()}
          onPermissionModeChange={vi.fn()}
          onSubmit={vi.fn()}
        />
      </TooltipProvider>,
    ),
  )
  expect(document.querySelector('.composer-rich')).not.toBeNull()
  return [...document.querySelectorAll('[data-fold^="permission"]')].map(
    (fold) => [fold.getAttribute('data-fold'), fold.textContent?.trim()],
  )
}

it('shows the mode where the mode decides', async () => {
  expect(await folds(null)).toEqual([['permissions', 'Manual']])
})

it.each([
  ['nothing asks', NO_APPROVAL_WORKER],
  ['Claude Code skips the prompts', claudeCodePermissions(null, true)],
])('says what holds instead: %s', async (_what, note) => {
  expect(note).not.toBeNull()
  expect(await folds(note)).toEqual([['permission-note', note?.label]])
})
