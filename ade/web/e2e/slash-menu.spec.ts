import type { Page, TestInfo } from '@playwright/test'
import { expect, openSession, test } from './harness-stack'

/*
 * The composer's `/` menu in a real console, on the scripted stack of harness
 * integration UI-007: what it lists, that a command does what its row says,
 * and that nothing typed gets lost.
 */
const REPLY = "Five attempts cover the provider's usual outage window."
const SIDE_REPLY = "Eight would outlast the delivery receipt's expiry."

test.use({ scenario: 'console-side-chat' })

const menu = (page: Page) => page.getByRole('listbox')
const row = (page: Page, name: string) =>
  menu(page).getByRole('option').filter({ hasText: name }).first()
const composer = (page: Page) =>
  page.getByRole('textbox', { name: 'message composer' })
const pictures = (page: Page, info: TestInfo) => (name: string) =>
  page.screenshot({ path: info.outputPath(`${name}.png`) })

/** A goal, in the copy the harness keeps of it on the chat. */
const goalSetter =
  (stack: { ready: { session: { id: string } }; invoke: Invoke }) =>
  (over: object) => {
    const session_id = stack.ready.session.id
    const goal = {
      id: 'goal_1a',
      session_id,
      objective: 'The export keeps every receipt, and all of its tests pass',
      status: 'active',
      turn: 4,
      max_turns: 25,
      started_at: Date.now() - 12 * 60_000,
      checks: 3,
      cost_usd: 0.012,
      last_check: { met: false, reason: 'Two tests still fail.', at: 1 },
    }
    return stack.invoke('session::patch-meta', {
      session_id,
      set: { goal: { ...goal, ...over } },
    })
  }
type Invoke = (
  functionId: string,
  data: Record<string, unknown>,
) => Promise<unknown>

test('lists, finds, and carries out what the page does itself', async ({
  page,
  stack,
}, info) => {
  const picture = pictures(page, info)
  const conversation = stack.ready.session.id
  await page.setViewportSize({ width: 1440, height: 900 })
  await openSession(page, stack)
  const transcript = page.locator(`[data-chat-session-id="${conversation}"]`)
  const input = composer(page)

  // Before a reply there is nothing a side chat could start from.
  await input.click()
  await page.keyboard.type('/side')
  await expect(row(page, 'side')).toHaveAttribute('aria-disabled', 'true')
  await expect(row(page, 'side')).toContainText('has none yet')
  await picture('1-not-yet')
  await page.keyboard.press('Escape')
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.press('Backspace')

  const completed = stack.waitForTurnCompleted()
  await stack.send()
  expect(await completed).toMatchObject({ status: 'completed' })
  await expect(transcript).toContainText(REPLY)

  await input.click()
  await page.keyboard.type('/')
  for (const name of ['model', 'side', 'btw', 'compact']) {
    await expect(row(page, name)).toBeVisible()
  }
  await picture('2-menu')

  // Nothing found: the menu says so and Enter belongs to the message again.
  await page.keyboard.type('zzz')
  await expect(page.getByText('No matching command')).toBeVisible()
  await picture('3-nothing')
  for (let i = 0; i < 4; i += 1) await page.keyboard.press('Backspace')

  // Behind other words only what works there, and the words stay.
  await page.keyboard.type('Fix it /')
  await expect(row(page, 'model')).toBeVisible()
  await expect(row(page, 'compact')).toHaveCount(0)
  await page.keyboard.type('mod')
  await page.keyboard.press('Enter')
  await expect(
    page.locator('[data-model-picker-content]').first(),
  ).toBeVisible()
  await expect(input).toHaveText('Fix it')
  await picture('4-model')
  await page.keyboard.press('Escape')
  await input.click()
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.press('Backspace')

  // The question goes to a new side chat and is answered there.
  await page.keyboard.type('/side Why five attempts and not eight?')
  await page.keyboard.press('Enter')
  const side = page.locator('[data-side-chat-view]')
  await expect(side).toContainText(SIDE_REPLY)
  await expect(
    side.locator('[data-message-role="user"]').filter({ hasText: 'not eight' }),
  ).toHaveCount(1)
  await expect(transcript).not.toContainText('not eight')
  await expect(input).toHaveText('')
  await picture('5-side')

  // The picker opens on the name behind the command.
  await input.click()
  await page.keyboard.type('/model zzz')
  await page.keyboard.press('Enter')
  await expect(
    page.locator('[data-model-picker-content] input').first(),
  ).toHaveValue('zzz')
  await expect(input).toHaveText('')
  await picture('6-model-search')
  await page.keyboard.press('Escape')
})

test('a goal stands above the composer until it is met', async ({
  page,
  stack,
}, info) => {
  const picture = pictures(page, info)
  const setGoal = goalSetter(stack)
  await page.setViewportSize({ width: 1440, height: 900 })
  await openSession(page, stack)
  const line = page.locator('[data-goal]')
  await setGoal({})
  await expect(line).toContainText('turn 4 of 25')
  await line.getByRole('button', { name: /turn 4/ }).click()
  await expect(page.getByText('Last check: Two tests')).toBeVisible()
  await picture('7-goal')
  await page.keyboard.press('Escape')
  await setGoal({
    status: 'met',
    message: 'The model says the goal is met: 41 passed, 0 failed.',
    last_check: { met: true, reason: '41 passed, 0 failed.', at: 2 },
  })
  await expect(line).toContainText('The model says the goal is met')
  await picture('8-goal-met')
})

test('on a phone the menu and the goal stay inside the screen', async ({
  page,
  stack,
}, info) => {
  const picture = pictures(page, info)
  const setGoal = goalSetter(stack)
  await page.setViewportSize({ width: 390, height: 844 })
  await openSession(page, stack)
  await composer(page).click()
  await page.keyboard.type('/')
  await expect(row(page, 'model')).toBeVisible()
  const box = await menu(page).boundingBox()
  expect(box?.x).toBeGreaterThanOrEqual(0)
  expect((box?.x ?? 0) + (box?.width ?? 999)).toBeLessThanOrEqual(390)
  await picture('9-phone')
  await page.keyboard.press('Escape')
  const line = page.locator('[data-goal]')
  await setGoal({ status: 'paused', why: 'budget', message: 'It is used up.' })
  await expect(
    line.getByRole('button', { name: 'Resume the goal' }),
  ).toBeVisible()
  const end = await line.boundingBox()
  expect((end?.x ?? 0) + (end?.width ?? 999)).toBeLessThanOrEqual(390)
  await picture('10-phone-goal')
})
