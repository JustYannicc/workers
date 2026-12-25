import { expect, expectPassingResult, openSession, test } from './harness-stack'

test.use({
  scenario: 'streamed-text',
  viewport: { width: 1440, height: 900 },
})

// The dialog and the row's menu against the real harness: what it stores is
// read back through `harness::links`, never from the page.
test('a person links an issue to the chat, and unlinks it again', async ({
  page,
  stack,
}) => {
  const completed = stack.waitForTurnCompleted()
  await stack.send()
  expect(await completed).toMatchObject({ status: 'completed' })
  await openSession(page, stack)

  const linked = async () =>
    (
      (await stack.invoke('harness::links', {
        session_id: stack.ready.session.id,
      })) as { items: Record<string, unknown>[] }
    ).items
  expect(await linked()).toEqual([])

  const openPane = async () => {
    const toggle = page.locator('[data-context-pane-button]')
    if ((await toggle.getAttribute('aria-label')) !== 'Hide context pane')
      await toggle.click()
  }
  await openPane()
  const section = page
    .locator('aside[aria-label="Context pane"]')
    .getByRole('region', { name: 'Pull requests and issues', exact: true })
  await section
    .getByRole('button', { name: 'Link a pull request or issue' })
    .click()
  const dialog = page.getByRole('dialog')
  // No worker of this service runs here, so nobody asks for its title.
  await dialog
    .getByRole('textbox')
    .fill('https://gitlab.com/acme/shop/-/issues/7#note_1')
  await dialog.getByRole('button', { name: 'Link', exact: true }).click()
  await expect(dialog).toHaveCount(0)

  const menu = section.getByRole('button', {
    name: 'Actions for #7',
    exact: true,
  })
  await expect(section).toContainText('#7acme/shop')
  await expect(section).toContainText('GitLab')
  expect(await linked()).toMatchObject([
    {
      id: 'issue:gitlab.com/acme/shop#7',
      url: 'https://gitlab.com/acme/shop/-/issues/7',
      source: 'manual',
    },
  ])

  // It is the chat's, not the tab's.
  await openSession(page, stack)
  await openPane()
  await expect(section).toContainText('#7acme/shop')

  await section.getByText('#7', { exact: true }).hover()
  await menu.click()
  await page.getByRole('menuitem', { name: 'Unlink', exact: true }).click()
  await expect(menu).toHaveCount(0)
  await expect.poll(linked).toEqual([])

  expectPassingResult(await stack.finish())
})
