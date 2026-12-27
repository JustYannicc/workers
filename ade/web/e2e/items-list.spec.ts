import type { ListRequest } from '../src/pages/Items/types'
import { expect, test } from './harness-stack'
import {
  listOf,
  openPullRequests,
  pullRequest,
  rowOf,
  serve,
} from './items-service'

test.use({ scenario: 'streamed-text' })

test('the list goes by the worker’s event, its filters and its choices', async ({
  page,
  stack,
}) => {
  const items = [pullRequest('1'), pullRequest('2')]
  const service = await serve(stack, {
    'items::list': (request: ListRequest) =>
      listOf(
        request.filters?.labels?.includes('storm') ? [items[1]] : items,
        request,
      ),
    'items::choices': () => ({
      choices: [{ id: 'storm', name: 'storm' }],
      problems: [],
    }),
  })
  try {
    await openPullRequests(page, stack)
    await expect(rowOf(page, items[0])).toContainText('Change 1')
    await expect(rowOf(page, items[1])).toBeVisible()

    // Somebody renames it at the service.
    items[0] = pullRequest('1', {
      title: 'Read the tide twice',
      updated_at: '2026-12-02T11:00:00Z',
    })
    await service.ring(items[0])
    await expect(rowOf(page, items[0])).toContainText('Read the tide twice')

    // What can be chosen is asked for at the service, and what is chosen too.
    await page.getByRole('button', { name: 'Filters' }).click()
    await page.getByRole('menuitem', { name: 'Labels' }).click()
    await page.getByRole('menuitemcheckbox', { name: 'storm' }).click()
    await expect(rowOf(page, items[0])).toHaveCount(0)
    await expect(rowOf(page, items[1])).toBeVisible()
    expect(service.asked('items::choices')[0]).toMatchObject({
      field: 'label',
    })
    expect(service.asked('items::list').at(-1)).toMatchObject({
      kind: 'pull_request',
      filters: { labels: ['storm'] },
    })
  } finally {
    await service.stop()
  }
})
