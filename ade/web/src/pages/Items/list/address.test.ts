import { expect, it } from 'vitest'
import type { WorkerSource } from '../api/queries'
import { itemAt } from './address'

const source = (worker: string, host: string, more = {}) =>
  ({ worker, host, kinds: ['pull_request', 'issue'], ...more }) as WorkerSource
const sources = [
  source('hub', 'git.example.com'),
  source('lab', 'lab.example.com:8443'),
  source('hub', 'out.example.com', { problem: { code: 'not_signed_in' } }),
]
const idAt = (text: string) => itemAt(text, sources)?.id

it('finds the item an address means, on whichever page of it', () => {
  expect(
    itemAt('https://git.example.com/Quay/Tide/pull/48/files?w=1', sources),
  ).toEqual({
    worker: 'hub',
    id: 'pull_request:git.example.com/quay/tide#48',
  })
  expect(idAt('https://git.example.com/quay/tide/issues/7#comment-1')).toBe(
    'issue:git.example.com/quay/tide#7',
  )
  expect(
    idAt(
      'https://lab.example.com:8443/quay/north/tide/-/merge_requests/3/diffs',
    ),
  ).toBe('pull_request:lab.example.com:8443/quay/north/tide#3')
})

it('leaves other addresses to the search', () => {
  for (const text of [
    'https://git.example.com/quay/tide',
    'https://git.example.com/quay/tide/pull/new',
    'https://elsewhere.example.com/quay/tide/pull/48',
    'https://out.example.com/quay/tide/pull/48',
    'timetable',
  ])
    expect(idAt(text)).toBeUndefined()
})
