// @vitest-environment jsdom

import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ChatProject } from '@/lib/backend/projects'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

vi.mock('@/components/chat/DirectoryPicker', () => ({
  DirectoryPicker: ({ onChange }: { onChange: (dir: string) => void }) => (
    <button type="button" onClick={() => onChange('/work/acme')}>
      Add folder
    </button>
  ),
}))
const engine = vi.hoisted(() => ({ call: vi.fn() }))
vi.mock('@/lib/iii-client', () => ({ getIiiClient: async () => engine }))

import { ProjectDialog } from './ProjectDialog'

const FILE = 'shell::workspace::project-file'
const said = {
  path: '/work/acme/iii.project.json',
  name: 'Acme Web',
  color: 'teal',
  icon: null,
  ignored: [],
  error: null,
}
const billing: ChatProject = {
  id: 'prj_billing',
  name: 'billing',
  color: 'blue',
  folders: ['/work/billing'],
  created_at_ms: 0,
  updated_at_ms: 0,
}

let root: Root | null = null
let host: HTMLElement | null = null
/** What the ide answers; a test can hold it back. */
let answer: () => Promise<unknown>

async function render() {
  const save = vi.fn(async (input: { name: string }) => ({
    project: { ...billing, name: input.name },
    moved: 0,
  }))
  host = document.createElement('div')
  document.body.appendChild(host)
  root = createRoot(host)
  await act(async () =>
    root?.render(
      <TooltipProvider delay={0}>
        <ProjectDialog
          open
          onOpenChange={vi.fn()}
          projects={[billing]}
          conversations={[]}
          project={billing}
          save={save}
        />
      </TooltipProvider>,
    ),
  )
  return save
}

function close() {
  act(() => root?.unmount())
  host?.remove()
  root = null
}

beforeEach(() => {
  setChatCapabilitiesForTests({ projectFiles: true })
  answer = async () => said
  engine.call.mockReset()
  engine.call.mockImplementation(async (fn: string) => {
    if (fn === FILE) return answer()
    throw new Error('no engine in tests')
  })
})
afterEach(() => {
  close()
  setChatCapabilitiesForTests(null)
})

const dialog = () => document.querySelector('[role="dialog"]') as HTMLElement
const nameInput = () =>
  dialog().querySelector('input[name="project-name"]') as HTMLInputElement
const color = () =>
  dialog()
    .querySelector('[role="radio"][aria-checked="true"]')
    ?.getAttribute('aria-label')
const note = () =>
  dialog().querySelector('[data-project-file-note]')?.textContent
/** A button or a swatch, by its text or its label. */
const click = (text: string) =>
  act(async () => {
    const all = dialog().querySelectorAll<HTMLElement>('button, [role="radio"]')
    const wanted = [...all].find(
      (one) =>
        one.textContent?.trim() === text ||
        one.getAttribute('aria-label') === text,
    )
    if (!wanted) throw new Error(`no ${text}`)
    wanted.click()
  })
const type = (value: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      'value',
    )?.set?.call(nameInput(), value)
    nameInput().dispatchEvent(new Event('input', { bubbles: true }))
  })
const asked = () => engine.call.mock.calls.filter(([fn]) => fn === FILE)

/** Holds the ide's answer back until it is let go. */
function late() {
  let give: (value: unknown) => void = () => {}
  const coming = new Promise((resolve) => {
    give = resolve
  })
  answer = () => coming
  return () => act(async () => give(said))
}

describe("Edit project with a repository's own file", () => {
  it('never writes over what a person chose', async () => {
    const give = late()
    const save = await render()
    await type('Mine')
    await click('Rose')
    await give()
    expect(nameInput().value).toBe('Mine')
    expect(color()).toBe('Rose, selected')
    // Emptied on purpose is a choice, too.
    await type('')
    expect(nameInput().value).toBe('')
    await type('Mine')
    await click('Save')
    expect(save).toHaveBeenCalledWith(
      expect.objectContaining({ name: 'Mine', color: 'rose' }),
    )
  })

  it('reads newly added folders and drops the note when removed', async () => {
    await render()
    answer = async () => ({ ...said, error: 'invalid' })
    await click('Add folder')
    expect(asked().at(-1)).toEqual([
      FILE,
      { folders: ['/work/billing', '/work/acme'] },
    ])
    expect(note()).toContain('invalid')
    late()
    await click('Remove /work/acme')
    expect(note()).toBeUndefined()
    expect(nameInput().value).toBe(billing.name)
    expect(color()).toBe('Sky, selected')
  })

  it('changes nothing, and says nothing when all of it counts', async () => {
    const save = await render()
    expect(asked()).toEqual([[FILE, { folders: ['/work/billing'] }]])
    expect(nameInput().value).toBe('billing')
    expect(color()).toBe('Sky, selected')
    expect(note()).toBeUndefined()
    await click('Save')
    expect(save).toHaveBeenCalledWith(
      expect.objectContaining({
        changed: expect.objectContaining({ name: false, color: false }),
      }),
    )
  })

  it('names what was left out, a few of many', async () => {
    const reason = "a repository can't set this"
    const fields = ['env', 'keys', 'folders', 'mcp', 'account']
    const ignored = fields.map((field) => ({ field, reason }))
    answer = async () => ({ ...said, ignored: ignored.slice(0, 1) })
    await render()
    expect(note()).toBe(`Left out of iii.project.json: "env" (${reason})`)
    close()
    answer = async () => ({ ...said, ignored, more_ignored: 5 })
    await render()
    expect(note()).toBe(
      `Left out of iii.project.json: "env" (${reason}), "keys" (${reason}), "folders" (${reason}), 7 more`,
    )
  })

  it('says why nothing counts', async () => {
    const error = 'line 3: expected `,` or `}`'
    answer = async () => ({ path: '/work/billing/t3.json', error })
    await render()
    expect(note()).toBe(`Nothing in t3.json counts: ${error}`)
  })
})
