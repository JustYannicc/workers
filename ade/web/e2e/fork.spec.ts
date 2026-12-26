import { expect, expectPassingResult, openSession, test } from './harness-stack'

/*
 * Forking a chat, on the scripted stack of harness integration UI-007
 * (`console-side-chat`), whose second generation answers a chat that starts
 * like the conversation: the same system prompt and tools, and its history up
 * to the reply. The run's own check (its `verify`) holds that both requests
 * carry the same ones, that nothing reaches the original, and that exactly two
 * generations ran, so neither making a copy nor its waiting words sent any.
 */
const MESSAGE =
  'The webhook retries five times before it gives up; explain why.'
const REPLY = "Five attempts cover the provider's usual outage window."
const NEXT_MESSAGE = 'Why five attempts and not eight?'
const NEXT_REPLY = "Eight would outlast the delivery receipt's expiry."
const WORDS = 'Try it with a queue instead.'

interface Meta {
  session_id: string
  title: string
  draft?: string | null
  forked_from?: string | null
}

test.describe('forks from the engine', () => {
  test.use({ scenario: 'console-side-chat' })

  test('a copy made at a reply goes on by itself, and one made with words keeps them unsent', async ({
    page,
    stack,
  }) => {
    const session = stack.ready.session.id
    const forks = async () =>
      (
        (await stack.invoke('session::list', { limit: 50 })) as {
          sessions: Meta[]
        }
      ).sessions.filter((meta) => meta.forked_from === session)
    const chat = (id: string) => page.locator(`[data-chat-session-id="${id}"]`)
    const composerOf = (id: string) =>
      chat(id).getByRole('textbox', { name: 'message composer' })

    const completed = stack.waitForTurnCompleted()
    await stack.send()
    expect(await completed).toMatchObject({ status: 'completed' })
    await page.setViewportSize({ width: 1440, height: 900 })
    await openSession(page, stack)
    await expect(chat(session)).toContainText(REPLY)

    // The button under the reply makes the copy and opens it.
    await chat(session).locator('[data-message-action="fork"]').first().click()
    await expect.poll(async () => (await forks()).length).toBe(1)
    const [copy] = await forks()
    expect(copy.title).toMatch(/ \(fork\)$/)
    await expect(chat(copy.session_id)).toContainText(MESSAGE)
    await expect(chat(copy.session_id)).toContainText(REPLY)
    const cameFrom = chat(copy.session_id).locator(
      `[data-forked-from="${session}"]`,
    )
    await expect(cameFrom).toContainText('Forked from')

    // It goes on where the original was.
    await composerOf(copy.session_id).click()
    await page.keyboard.type(NEXT_MESSAGE)
    await page.keyboard.press('Enter')
    await expect(chat(copy.session_id)).toContainText(NEXT_REPLY)

    // The line leads back, and the reply there leads to the copy.
    await cameFrom.locator(`[data-mention-id="${session}"]`).click()
    await expect(
      chat(session).locator(`[data-fork-of-here="${copy.session_id}"]`),
    ).toContainText('Open fork')
    await expect(chat(session)).not.toContainText(NEXT_REPLY)

    // `/fork` with words: they wait in the new chat's composer.
    await composerOf(session).click()
    await page.keyboard.type(`/fork ${WORDS}`)
    await page.keyboard.press('Enter')
    await expect.poll(async () => (await forks()).length).toBe(2)
    const second = (await forks()).find(
      (meta) => meta.session_id !== copy.session_id,
    ) as Meta
    expect(second.draft).toBe(WORDS)
    await expect(composerOf(second.session_id)).toContainText(WORDS)
    await expect(chat(second.session_id)).not.toContainText(NEXT_REPLY)

    const result = await stack.finish()
    expectPassingResult(result)
    expect(result.evidence?.generations_consumed).toBe(2)
  })
})
