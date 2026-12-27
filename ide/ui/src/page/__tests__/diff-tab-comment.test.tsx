import type { FileDiffComment, FileDiffProps } from '@iii-dev/console-ui'
import type { ReactNode } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { addToChat } from '../add-to-chat'
import type { DiffSource } from '../diff-source'
import { DEFAULT_DIFF_OPTIONS, DiffTab } from '../DiffTab'

const seen = vi.hoisted(() => ({ diffs: [] as FileDiffProps[] }))
const copyText = vi.hoisted(() => vi.fn())

// The real components are supplied by the Console import map, not Node.
vi.mock('@iii-dev/console-ui', () => {
  const Pass = ({ children }: { children?: ReactNode }) => <>{children}</>
  return {
    Button: Pass,
    DropdownMenu: Pass,
    DropdownMenuCheckboxItem: Pass,
    DropdownMenuContent: Pass,
    DropdownMenuSeparator: () => null,
    DropdownMenuTrigger: Pass,
    FileDiff: (props: FileDiffProps) => {
      seen.diffs.push(props)
      return null
    },
    IconButton: Pass,
    Selector: () => null,
    StatusPanel: () => null,
  }
})
vi.mock('@iii-dev/console-ui/format', async (original) => ({
  ...(await original<typeof import('@iii-dev/console-ui/format')>()),
  copyText,
}))

const compose = vi.fn()

beforeEach(() => {
  compose.mockReset().mockReturnValue('composed')
  copyText.mockReset().mockResolvedValue(true)
})

let html = ''
function render(source: DiffSource, { takes = true, newContents = 'one\nTWO\n', options = DEFAULT_DIFF_OPTIONS } = {}) {
  seen.diffs.length = 0
  html = renderToStaticMarkup(
    <DiffTab
      path="src/a.ts"
      absPath="/w/src/a.ts"
      source={source}
      state={{ phase: 'ready', contents: { oldContents: 'one\ntwo\n', newContents } }}
      options={options}
      onOptionsChange={() => {}}
      onReload={() => {}}
      actions={{}}
      onAddToChat={addToChat(takes ? compose : undefined)}
    />,
  )
  return seen.diffs[0].commenting
}

const on = (side: 'old' | 'new'): FileDiffComment => ({
  side,
  first: 2,
  last: 2,
  lines: [side === 'old' ? 'two' : 'TWO'],
  changed: false,
  comment: 'Why?',
})
const text = () => compose.mock.calls[0][0].text

describe('a comment on a diff', () => {
  it('goes to the chat beside the IDE, on a line of its own and not sent', async () => {
    expect(await render({ type: 'uncommitted' })?.onAdd(on('new'))).toBeUndefined()
    expect(compose).toHaveBeenCalledExactlyOnceWith({
      text: '#file(/w/src/a.ts:2)\nWhy?',
      inline: false,
      beside: 'ext:ide',
      ifUnambiguous: true,
    })
  })

  it('quotes an old line', async () => {
    await render({ type: 'uncommitted' })?.onAdd(on('old'))
    expect(text()).toBe('/w/src/a.ts, old line 2 (HEAD to working copy):\n```\ntwo\n```\nWhy?')
  })

  it("quotes a commit's own line, which the file may no longer have", async () => {
    await render({ type: 'commit', sha: '0d5b60eaaa', parent: '1a2b3c4aaa' })?.onAdd(on('new'))
    expect(text()).toBe('/w/src/a.ts, line 2 (1a2b3c4 to 0d5b60e):\n```\nTWO\n```\nWhy?')
  })

  it.each([
    ['ambiguous', /^More than one chat is open, so the comment was copied\./],
    ['unavailable', /^No chat can open in this window, so the comment was copied\./],
  ])('is copied when the answer is %s, and the form is told so', async (result, said) => {
    compose.mockReturnValue(result)
    const commenting = render({ type: 'uncommitted' })
    expect(await commenting?.onAdd(on('new'))).toMatch(said)
    expect(copyText).toHaveBeenCalledExactlyOnceWith('#file(/w/src/a.ts:2)\nWhy?')
    copyText.mockResolvedValue(false)
    expect(await commenting?.onAdd(on('new'))).toMatch(/^Couldn't copy the comment\./)
  })

  it('is taken as added by an older console, which answers nothing', async () => {
    compose.mockReturnValue(undefined)
    expect(await render({ type: 'uncommitted' })?.onAdd(on('new'))).toBeUndefined()
    expect(copyText).not.toHaveBeenCalled()
  })

  it('can still be reached beside the notice of a diff that became empty', () => {
    const { draftKey } = render({ type: 'uncommitted' }) ?? {}
    expect(render({ type: 'uncommitted' }, { newContents: 'one\ntwo\n' })?.draftKey).toBe(draftKey)
    expect(html).toContain('No line changes')
    const options = { ...DEFAULT_DIFF_OPTIONS, hideWhitespace: true }
    expect(render({ type: 'uncommitted' }, { newContents: 'one\n two\n', options })?.draftKey).toBe(draftKey)
    expect(html).toContain('Only whitespace changed')
  })

  it('keeps what is half written apart by file and by diff', () => {
    const key = (source: DiffSource) => render(source)?.draftKey
    expect(key({ type: 'staged' })).toBe(key({ type: 'staged' }))
    expect(key({ type: 'staged' })).not.toBe(key({ type: 'unstaged' }))
  })

  it('is not offered on a console that takes no text', () => {
    expect(render({ type: 'uncommitted' }, { takes: false })).toBeUndefined()
  })
})
