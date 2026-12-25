// @vitest-environment jsdom
import { QueryClient } from '@tanstack/react-query'
import { act } from 'react'
import { expect, it } from 'vitest'
import type { Talk } from '../../types'
import {
  answerAt,
  calls,
  file,
  nearTheEnd,
  part,
  place,
  press,
  settle,
  show,
} from './files-tab.fixtures'

const talk = (more: Partial<Talk> = {}): Talk => ({
  id: 't1',
  at: '2026-12-01T00:00:00Z',
  kind: 'thread',
  body: { markup: 'markdown', value: 'Is this right?' },
  on: { path: 'a.ts', new_line: 2, head_sha: 'aaa' },
  ...more,
})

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

it('folds what is ticked on the service, unless it has changed since', async () => {
  const ticked = { viewed: true }
  calls.callWorker.mockResolvedValue(
    part([
      file('a.ts', ticked),
      file('b.ts', { ...ticked, changed_since: true }),
    ]),
  )
  await show(answerAt('aaa'))
  expect(place.textContent).toContain('1 / 2 viewed')
  await press('Unfold a.ts')
  await press('Fold b.ts')
})

it('shows a conversation at its line, and says how many are missing', async () => {
  calls.callWorker.mockResolvedValue(
    part([file('a.ts')], {
      threads: [talk(), talk({ id: 't2', on: null })],
      more_threads: 4,
    }),
  )
  await show(answerAt('aaa'))
  expect(place.querySelector('[data-file="a.ts"]')?.textContent).toContain(
    'Is this right?',
  )
  expect(place.textContent).toContain('4 more conversations')
  await press(/^Conversations not on/)
  expect(place.textContent?.match(/Is this right/g)).toHaveLength(2)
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

it('shows one commit alone, without what is said on the whole', async () => {
  calls.callWorker.mockImplementation(async (_worker, _name, { commit }) =>
    commit ? part([file('b.ts')]) : part([file('a.ts')], { threads: [talk()] }),
  )
  const sha = 'c0ffee1'
  const answer = answerAt('aaa')
  await show({
    ...answer,
    talk: [{ id: 'c1', at: '', kind: 'commit', name: 'Lift it', sha }],
  })
  expect(place.textContent).toContain('Is this right?')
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
  expect(place.textContent).not.toContain('Is this right?')
})

it('reads the patches again when it goes into another branch now', async () => {
  let version = 'v1'
  calls.callWorker.mockImplementation(async () =>
    part([file(`${version}.ts`)], { version }),
  )
  const queries = new QueryClient()
  await show(answerAt('aaa'), queries)
  version = 'v2'
  await act(() => queries.invalidateQueries({ queryKey: ['items', 'threads'] }))
  await settle()
  expect(place.querySelector('[data-file="v2.ts"]')).not.toBeNull()
  // The first part, what is said, and the first part again.
  expect(calls.callWorker).toHaveBeenCalledTimes(3)
})

it('says what it can’t show, and whitespace only where it is that', async () => {
  localStorage.setItem('iii::diff-prefs', '{"diffIgnoreWhitespace":true}')
  const url = 'https://git.example.com/pier/crane/file'
  calls.callWorker.mockResolvedValue(
    part([
      file('space.ts', { patch: '@@ -1 +1 @@\n-one\n+ one' }),
      file('merge.ts', {
        patch: '@@@ -1,1 -1,1 +1,2 @@@\n  one\n++two',
        url,
      }),
      file('broken.ts', { patch: '@@ what @@\n+two' }),
    ]),
  )
  await show(answerAt('aaa'))
  const said = (path: string) =>
    place.querySelector(`[data-file="${path}"]`)?.textContent
  expect(said('space.ts')).toContain('Only whitespace has changed.')
  for (const path of ['merge.ts', 'broken.ts']) {
    expect(said(path)).toContain('This change can’t be shown here.')
    expect(said(path)).not.toContain('whitespace')
  }
  expect(place.querySelector(`a[href="${url}"]`)).not.toBeNull()
})

it('says why a deleted file has no lines', async () => {
  const none = { patch: null, no_patch: 'none' as const }
  calls.callWorker.mockResolvedValue(
    part([
      file('gone.ts', { ...none, status: 'removed', additions: 0 }),
      file('new.ts', { ...none, status: 'added', additions: 0 }),
    ]),
  )
  await show(answerAt('aaa'))
  expect(place.textContent).toContain('A deleted file that was empty')
  expect(place.textContent).toContain('A new file that is empty')
})
