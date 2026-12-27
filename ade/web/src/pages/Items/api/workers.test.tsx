// @vitest-environment jsdom

import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, expect, it, vi } from 'vitest'
import { problemOf } from './calls'
import { useItemWorkers } from './queries'

const mocks = vi.hoisted(() => ({
  there: [] as string[],
  changed: () => {},
}))
vi.mock('./calls', async (original) => ({
  ...(await original<typeof import('./calls')>()),
  findItemWorkers: async () => mocks.there,
}))
vi.mock('@/hooks/use-workers-changed', () => ({
  useWorkersChanged: ({ onChange }: { onChange: () => void }) => {
    mocks.changed = onChange
  },
}))

afterEach(() => vi.unstubAllGlobals())

it('keeps a worker that restarts, and reads all again once it is back', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  let workers: string[] = []
  function Page() {
    workers = useItemWorkers().workers
    return null
  }
  const queries = new QueryClient()
  const root = createRoot(document.createElement('div'))
  const change = async (there: string[]) => {
    mocks.there = there
    await act(async () => mocks.changed())
    await act(() => new Promise((done) => setTimeout(done, 5)))
  }
  mocks.there = ['github', 'gitlab']
  await act(async () =>
    root.render(
      <QueryClientProvider client={queries}>
        <Page />
      </QueryClientProvider>,
    ),
  )
  await change(['github', 'gitlab'])
  expect(workers).toEqual(['github', 'gitlab'])

  const list = ['items', 'list', 'all']
  queries.setQueryData(list, 'rows')
  await change([])
  expect(workers).toEqual(['github', 'gitlab'])
  expect(queries.getQueryState(list)?.isInvalidated).toBe(false)

  await change(['github', 'gitlab', 'jira'])
  expect(workers).toEqual(['github', 'gitlab', 'jira'])
  expect(queries.getQueryState(list)?.isInvalidated).toBe(true)
  await act(async () => root.unmount())
})

it('says in words that a worker is away', () => {
  const error = Object.assign(new Error('Function x::items::list not found'), {
    code: 'function_not_found',
  })
  expect(problemOf(error)).toEqual({
    code: 'unavailable',
    message: 'Its worker isn’t running at the moment.',
  })
})
