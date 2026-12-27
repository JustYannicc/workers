import { connect } from 'node:net'
import { expect, openSession, test } from './harness-stack'

/*
 * A chat's running servers, against the isolated stack of UI-011: the engine,
 * the harness, the `ide` worker and the console are real, and so are the two
 * small servers that the agent starts with `shell::exec_bg`. Only the model is
 * scripted. What the panel does with odd answers and failures is in
 * ChatContextPanel.servers.test.tsx and ChatPanel.removal.test.tsx.
 */
test.use({
  scenario: 'console-chat-servers',
  viewport: { width: 1440, height: 900 },
})

interface Server {
  name?: string
  port: number
  session_id?: string
  from?: string
  can_stop: boolean
}

/** Whether something accepts a connection there: asked of the port itself. */
const listens = (port: number) =>
  new Promise<boolean>((resolve) => {
    const socket = connect({ host: '127.0.0.1', port })
    const end = (is: boolean) => {
      socket.destroy()
      resolve(is)
    }
    socket.setTimeout(2_000, () => end(false))
    socket.once('connect', () => end(true))
    socket.once('error', () => end(false))
  })

test("a chat's servers are listed, end at Stop, and end with the chat", async ({
  page,
  stack,
}) => {
  const { id: session_id, title } = stack.ready.session
  /** The chat's servers as the worker itself lists them, by name. */
  const listed = async () => {
    const { servers } = (await stack.invoke('shell::servers::list', {
      all: true,
    })) as { servers: Server[] }
    return servers
      .filter((server) => server.session_id === session_id)
      .sort((a, b) => (a.name ?? '').localeCompare(b.name ?? ''))
  }
  const names = async () => (await listed()).map(({ name }) => name)

  const completed = stack.waitForTurnCompleted()
  await stack.send()
  expect(await completed).toMatchObject({ status: 'completed' })
  await expect.poll(names).toEqual(['printer', 'till'])
  const [printer, till] = await listed()
  for (const server of [printer, till]) {
    expect(server).toMatchObject({ from: 'agent', can_stop: true })
    expect(await listens(server.port)).toBe(true)
  }

  await openSession(page, stack)
  const toggle = page.locator('[data-context-pane-button]')
  const pane = page.locator('aside[aria-label="Context pane"]')
  // It keeps how it was left, so open or closed at first.
  await expect(async () => {
    if ((await toggle.getAttribute('aria-label')) !== 'Hide context pane')
      await toggle.click()
    await expect(pane).toBeVisible({ timeout: 2_000 })
  }).toPass()
  const servers = pane.getByRole('region', { name: 'Servers', exact: true })
  const row = ({ name, port }: Server) =>
    servers.getByRole('button', {
      name: `Open ${name} on ${port}`,
      exact: true,
    })
  await expect(row(till)).toBeVisible()
  await expect(row(printer)).toBeVisible()

  // One click: it is this chat's own.
  await row(till).hover()
  await servers
    .getByRole('button', { name: `Stop till on ${till.port}`, exact: true })
    .click()
  await expect(row(till)).toHaveCount(0)
  await expect.poll(() => listens(till.port)).toBe(false)
  // Its neighbour was not meant.
  await expect(row(printer)).toBeVisible()
  expect(await listens(printer.port)).toBe(true)

  await page.getByRole('button', { name: `open ${title}`, exact: true }).hover()
  await page
    .getByRole('button', { name: `more actions for ${title}`, exact: true })
    .first()
    .click()
  await page.getByRole('menuitem', { name: 'Delete', exact: true }).click()
  const question = page.getByRole('alertdialog')
  await expect(question).toContainText(
    `1 server still runs: printer on ${printer.port}`,
  )
  await expect(
    question.getByRole('checkbox', { name: 'Stop it too' }),
  ).toBeChecked()
  expect(await listens(printer.port)).toBe(true)
  await question
    .getByRole('button', { name: /^(Delete|Stop and delete)$/ })
    .click()
  await expect(question).toHaveCount(0)
  await expect.poll(() => listens(printer.port)).toBe(false)
  await expect.poll(names).toEqual([])
})
