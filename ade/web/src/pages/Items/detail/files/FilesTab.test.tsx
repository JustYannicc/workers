// @vitest-environment jsdom
import type { CodeViewItem } from '@pierre/diffs'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, Fragment, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type {
  ChangedFile,
  FilesAnswer,
  ItemAction,
  ItemAnswer,
  Talk,
} from '../../types'
import type { Notes } from './threads'

const calls = vi.hoisted(() => ({
  callWorker: vi.fn(),
  runAction: vi.fn(),
  comment: (_id: string, _line: number) => {},
}))
vi.mock('../../data/calls', async (original) => ({
  ...(await original<object>()),
  callWorker: calls.callWorker,
  runAction: calls.runAction,
}))
// The viewer needs a layout; its slots are what is tested here.
vi.mock('@pierre/diffs/react', () => ({
  CodeView: (props: {
    items: CodeViewItem<Notes>[]
    options: { onLineSelectionEnd: (range: object, context: object) => void }
    renderHeaderPrefix: (item: object) => ReactNode
    renderHeaderMetadata: (item: object) => ReactNode
    renderAnnotation: (note: object, item: object) => ReactNode
    renderCodeViewFooter: () => ReactNode
  }) => {
    calls.comment = (id, line) =>
      props.options.onLineSelectionEnd(
        { start: line, end: line, side: 'additions', endSide: 'additions' },
        { item: props.items.find((item) => item.id === id) },
      )
    return (
      <div>
        {props.items.map((item) => (
          <section key={item.id} data-file={item.id}>
            {props.renderHeaderPrefix(item)}
            {props.renderHeaderMetadata(item)}
            {item.collapsed
              ? null
              : item.annotations?.map((note) => (
                  <Fragment key={note.lineNumber}>
                    {props.renderAnnotation(note, item)}
                  </Fragment>
                ))}
          </section>
        ))}
        {props.renderCodeViewFooter()}
      </div>
    )
  },
}))

const { FilesTab } = await import('./FilesTab')

const action = (name: string, more: Partial<ItemAction> = {}): ItemAction => ({
  action: name,
  function_id: `made-up::${name}`,
  input: { id: 'x' },
  asks: false,
  ...more,
})
const REVIEW = action('review', {
  needs: [
    { field: 'body', name: 'Review', required: false },
    {
      field: 'comments',
      name: 'Comments',
      required: false,
      of: 'line_comments',
    },
  ],
})
const COMMENT = action('comment', {
  needs: [
    { field: 'text', name: 'Comment', required: true },
    { field: 'on', name: 'Line', required: false, of: 'line' },
  ],
})

const file = (path: string, more: Partial<ChangedFile> = {}): ChangedFile => ({
  path,
  status: 'modified',
  additions: 1,
  deletions: 0,
  patch: '@@ -1,2 +1,3 @@\n one\n+two\n three',
  viewed: false,
  can: [
    action('view_file', {
      needs: [{ field: 'viewed', name: 'Seen', required: true, of: 'boolean' }],
    }),
  ],
  ...more,
})
const part = (files: ChangedFile[], more: Partial<FilesAnswer> = {}) => ({
  head_sha: 'aaa',
  version: 'v1',
  files,
  total: files.length,
  threads: [],
  problems: [],
  read_at: '2026-12-01T00:00:00Z',
  refresh_after_ms: 60_000,
  ...more,
})
const answerAt = (
  head_sha: string,
  can: ItemAction[] = [REVIEW],
): ItemAnswer => ({
  item: {
    id: 'pull_request:git.example.com/pier/crane#1',
    kind: 'pull_request',
    provider: 'made-up',
    host: 'git.example.com',
    scope: 'pier/crane',
    key: '1',
    label: '#1',
    url: 'https://git.example.com/pier/crane/1',
    title: 'Lift more',
    state: { category: 'open' },
    created_at: '2026-12-01T00:00:00Z',
    updated_at: '2026-12-01T00:00:00Z',
    branch: { head: 'lift', base: 'main', head_sha },
  },
  body: { markup: 'markdown', value: '' },
  talk: [],
  can,
  unread: [],
  problems: [],
  read_at: '2026-12-01T00:00:00Z',
  refresh_after_ms: 60_000,
})

let root: Root
let place: HTMLElement
let nearTheEnd: () => void

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  const seen = new Set<IntersectionObserverCallback>()
  nearTheEnd = () => {
    for (const callback of [...seen])
      callback(
        [{ isIntersecting: true }] as IntersectionObserverEntry[],
        null as never,
      )
  }
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      constructor(private callback: IntersectionObserverCallback) {}
      observe() {
        seen.add(this.callback)
      }
      disconnect() {
        seen.delete(this.callback)
      }
    },
  )
  localStorage.clear()
  calls.callWorker.mockReset()
  calls.runAction.mockReset().mockResolvedValue({})
  place = document.body.appendChild(document.createElement('div'))
  root = createRoot(place)
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.replaceChildren()
  vi.unstubAllGlobals()
})

const settle = () =>
  act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 5))
  })
async function show(answer: ItemAnswer, client = new QueryClient()) {
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <FilesTab worker="made-up" answer={answer} visible />
      </QueryClientProvider>,
    ),
  )
  await settle()
}
const button = (name: string | RegExp) => {
  const all = [...document.querySelectorAll<HTMLElement>('button')]
  const found = all.find((one) => {
    const label = one.getAttribute('aria-label') ?? one.textContent ?? ''
    return typeof name === 'string' ? label === name : name.test(label)
  })
  if (!found) throw new Error(`No button ${name}`)
  return found
}
const press = async (name: string | RegExp) => {
  await act(async () => button(name).click())
  await settle()
}
const write = async (text: string) => {
  const box = place.querySelector('textarea') as HTMLTextAreaElement
  await act(async () => {
    Object.getOwnPropertyDescriptor(
      HTMLTextAreaElement.prototype,
      'value',
    )?.set?.call(box, text)
    box.dispatchEvent(new Event('input', { bubbles: true }))
  })
}
const commentOn = async (path: string, line: number, text: string) => {
  await act(async () => calls.comment(path, line))
  await write(text)
  await press('Add to review')
}

it('stops after a part that fails, and goes on when asked to', async () => {
  calls.callWorker
    .mockResolvedValueOnce(part([file('a.ts')], { total: 2, next: 'p2' }))
    .mockRejectedValueOnce(new Error('It broke'))
    .mockResolvedValueOnce(part([file('b.ts')], { total: 2 }))
  await show(answerAt('aaa'))
  expect(place.textContent).toContain('1 of 2 files')
  await act(async () => nearTheEnd())
  await settle()
  expect(place.textContent).toContain('It broke')
  expect(place.querySelector('[data-file="a.ts"]')).not.toBeNull()
  await act(async () => nearTheEnd())
  await settle()
  expect(calls.callWorker).toHaveBeenCalledTimes(2)
  await press('Try again')
  expect(place.querySelector('[data-file="b.ts"]')).not.toBeNull()
  expect(place.textContent).not.toContain('It broke')
})

it('says why there is no code at all', async () => {
  calls.callWorker.mockRejectedValue(new Error('No way to the service'))
  await show(answerAt('aaa'))
  expect(place.textContent).toContain('No way to the service')
  expect(place.textContent).not.toContain('No file has changed')
})

it('folds a ticked file and says when the tick wasn’t kept', async () => {
  calls.callWorker.mockResolvedValue(part([file('a.ts')]))
  await show(answerAt('aaa'))
  const box = () => place.querySelector<HTMLElement>('[role=checkbox]')
  await act(async () => box()?.click())
  await settle()
  expect(calls.runAction).toHaveBeenCalledWith(
    expect.objectContaining({ action: 'view_file' }),
    { viewed: true },
  )
  expect(button('Unfold a.ts')).toBeTruthy()
  expect(place.textContent).toContain('1 / 1 viewed')
  calls.runAction.mockRejectedValueOnce(
    Object.assign(new Error('Not yours'), { code: 'forbidden' }),
  )
  await act(async () => box()?.click())
  await settle()
  expect(place.textContent).toContain('Not yours')
  expect(place.textContent).toContain('1 / 1 viewed')
})

it('sends several comments as one review, each with its lines', async () => {
  calls.callWorker.mockResolvedValue(part([file('a.ts')]))
  await show(answerAt('aaa'))
  await commentOn('a.ts', 2, 'Why two?')
  await commentOn('a.ts', 3, 'And three?')
  expect(calls.runAction).not.toHaveBeenCalled()
  await press('Finish review')
  await press('Send 2 comments')
  const on = { path: 'a.ts', head_sha: 'aaa', version: 'v1' }
  expect(calls.runAction.mock.calls).toEqual([
    [
      REVIEW,
      {
        comments: [
          { on: { ...on, new_line: 2 }, body: 'Why two?' },
          { on: { ...on, old_line: 2, new_line: 3 }, body: 'And three?' },
        ],
      },
    ],
  ])
  expect(place.textContent).toContain('2 comments sent.')
})

it('sends one after the other where a review takes none, and keeps the rest', async () => {
  calls.callWorker.mockResolvedValue(part([file('a.ts')]))
  await show(answerAt('aaa', [COMMENT]))
  await commentOn('a.ts', 2, 'First')
  await commentOn('a.ts', 3, 'Second')
  calls.runAction
    .mockResolvedValueOnce({})
    .mockRejectedValueOnce(
      Object.assign(new Error('Locked'), { code: 'forbidden' }),
    )
  await press('Finish review')
  await press('Send 2 comments')
  expect(calls.runAction.mock.calls[0][1]).toMatchObject({ text: 'First' })
  expect(place.textContent).toContain('1 of 2 were sent')
  expect(place.textContent).toContain('1 comment not sent')
  expect(place.textContent).toContain('Second')
})

it('keeps what was written over a reload and a push, and says so', async () => {
  calls.callWorker.mockResolvedValue(part([file('a.ts')]))
  await show(answerAt('aaa'))
  await commentOn('a.ts', 2, 'Kept')
  await act(async () => calls.comment('a.ts', 3))
  await write('Half a sen')
  expect(place.textContent).not.toContain('may have changed')

  await act(async () => root.unmount())
  root = createRoot(place)
  calls.callWorker.mockResolvedValue(
    part([file('a.ts', { patch: '@@ -1,1 +1,2 @@\n one\n+two' })], {
      head_sha: 'bbb',
    }),
  )
  await show(answerAt('bbb'))
  expect(place.textContent).toContain('Kept')
  expect(place.textContent).toContain('may have changed')
  // Its line is gone, so it is written on below the code.
  expect(place.querySelector('textarea')?.value).toBe('Half a sen')
})

it('answers a conversation once, and keeps the text when it fails', async () => {
  const talk: Talk = {
    id: 't1',
    at: '2026-12-01T00:00:00Z',
    kind: 'thread',
    body: { markup: 'markdown', value: 'Is this right?' },
    on: { path: 'a.ts', new_line: 2, head_sha: 'aaa' },
    resolved: false,
    can: [action('comment'), action('resolve')],
  }
  calls.callWorker.mockResolvedValue(
    part([file('a.ts')], { threads: [talk], more_threads: 4 }),
  )
  await show(answerAt('aaa'))
  expect(place.querySelector('[data-file="a.ts"]')?.textContent).toContain(
    'Is this right?',
  )
  expect(place.textContent).toContain('4 more conversations')
  calls.runAction.mockRejectedValueOnce(new Error('timed out'))
  await press('Answer')
  await write('It is')
  await press('Answer')
  expect(calls.runAction).toHaveBeenCalledTimes(1)
  expect(place.textContent).toContain('it may have arrived')
  expect(place.querySelector('textarea')?.value).toBe('It is')
})

it('reads a file that was too big only when asked', async () => {
  calls.callWorker.mockImplementation(async (_worker, _name, { path }) =>
    part([file('big.ts', path ? {} : { patch: null, no_patch: 'too_big' })]),
  )
  await show(answerAt('aaa'))
  expect(place.textContent).toContain('too large to come')
  expect(calls.callWorker).toHaveBeenCalledTimes(1)
  await press('Read it')
  expect(calls.callWorker).toHaveBeenLastCalledWith(
    'made-up',
    'files',
    expect.objectContaining({ path: 'big.ts', head_sha: 'aaa' }),
  )
  expect(place.textContent).not.toContain('too large to come')
})

it('shows one commit alone, without ticks and comments', async () => {
  calls.callWorker.mockImplementation(async (_worker, _name, { commit }) =>
    commit ? part([file('b.ts', { can: null })]) : part([file('a.ts')]),
  )
  const sha = 'c0ffee1'
  const answer = answerAt('aaa')
  await show({
    ...answer,
    talk: [{ id: `commit:${sha}`, at: '', kind: 'commit', name: 'Lift it' }],
  })
  expect(button('Comment on a line')).toBeTruthy()
  await press(/All commits/)
  const choice = [...document.querySelectorAll('[role=menuitemradio]')].find(
    ({ textContent }) => textContent?.includes('Lift it'),
  ) as HTMLElement
  await act(async () => choice.click())
  await settle()
  expect(calls.callWorker).toHaveBeenLastCalledWith(
    'made-up',
    'files',
    expect.objectContaining({ commit: sha, head_sha: 'aaa' }),
  )
  expect(place.querySelector('[data-file="b.ts"]')).not.toBeNull()
  expect(place.querySelector('[role=checkbox]')).toBeNull()
  expect(() => button('Comment on a line')).toThrow()
})
