// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { OutOfUsage } from '@/lib/new-chats'
import { FallbackModelNotice } from './FallbackModelNotice'

vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)

const WHY: OutOfUsage = {
  selection: { harness: 'acp-claude', model: 'claude-code::opus' },
  name: 'Opus 5.6',
  using: 'GPT-6 Astra',
  provider: 'Claude Code',
  resetsAt: null,
  sent: {},
}
const onUseDefault = vi.fn()
const onDismiss = vi.fn()
let host: HTMLDivElement
let root: Root
const show = (over: Partial<OutOfUsage> = {}) =>
  act(async () =>
    root.render(
      <TooltipProvider>
        <FallbackModelNotice
          key={String(over.resetsAt)}
          outOfUsage={{ ...WHY, ...over }}
          onUseDefault={onUseDefault}
          onDismiss={onDismiss}
        />
      </TooltipProvider>,
    ),
  )
beforeEach(() => {
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
})

it('says which model, whose usage is up and until when', async () => {
  await show()
  expect(host.textContent).toContain('Using GPT-6 Astra')
  expect(host.textContent).toContain('Claude Code is out of usage')
  expect(host.textContent).not.toContain('resets')
  await show({ resetsAt: Date.now() + 3_600_000 })
  expect(host.textContent).toContain('· resets ')
})

it('goes back to the default, or away', async () => {
  await show()
  const button = [...host.querySelectorAll('button')].find(
    (one) => one.textContent === 'Use Opus 5.6',
  )
  await act(async () => button?.click())
  expect(onUseDefault).toHaveBeenCalled()
  await act(async () =>
    host
      .querySelector<HTMLElement>(
        '[aria-label="Dismiss fallback model notice"]',
      )
      ?.click(),
  )
  expect(onDismiss).toHaveBeenCalled()
})
