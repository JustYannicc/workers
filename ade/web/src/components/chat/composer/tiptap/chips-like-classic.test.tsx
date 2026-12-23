// @vitest-environment jsdom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { splitComposerTokens } from '@/lib/composer-editor/tokens'
import { LexicalShell } from '../../LexicalShell'
import { $fillComposerMarkdown } from '../../lexical/composer-markdown'

vi.mock('@/lib/iii-client', () => ({
  getIiiClient: () => new Promise(() => {}),
}))

const PILLS =
  '[data-function-id], [data-file-path], [data-slash-command], [data-worker-mention]'

/** How many pills the classic composer draws for a loaded draft. */
async function classicPills(draft: string): Promise<number> {
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  await act(async () =>
    root.render(
      <TooltipProvider>
        <LexicalShell
          onChange={() => {}}
          onSubmit={() => {}}
          clearToken={0}
          initialContent={() => $fillComposerMarkdown(draft)}
        />
      </TooltipProvider>,
    ),
  )
  const count = host.querySelectorAll(PILLS).length
  await act(async () => root.unmount())
  host.remove()
  return count
}

// Every way a draft can hold a token, or something that only looks like one.
it.each([
  'see @fn(engine::echo) and #file(src/a b.ts:3-9)',
  '/skill:coder/index do it',
  'end with /skill:review',
  '@kanban(id="AB-12") @session(id="c\\"1")',
  '@fn(a::b)@fn(c::d)#file(x)',
  '(@fn(a::b))',
  '`@fn(a::b)` and `#file(a.ts)`',
  'either/skill:x or me@kanban(id="1")',
  '@fn(has space) #file()',
  '@file(id="x") @fn(id="x")',
  '#file(\n- one\n- two)',
  '#file(\n@fn(a::b)',
  '- one #file(a.ts)\n  - two @fn(a::b)',
  '**#file(a.ts)** and _@fn(a::b)_',
  '```\n@fn(a::b)\n```\n@fn(c::d)',
  '~~~\n@fn(a::b)',
])('draws the chips the classic composer draws: %j', async (draft) => {
  const chips = splitComposerTokens(draft.replace(/^```\n[\s\S]*?\n```$/m, ''))
  expect(chips.filter((s) => s.type !== 'text')).toHaveLength(
    await classicPills(draft),
  )
})
