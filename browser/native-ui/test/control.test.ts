/** Control of a tab: the person takes it from the agent and gives it back. */
import { describe, expect, it } from 'vitest'
import { callsOf, exists, type FakeTab, start } from './fake'

const TAB: FakeTab = { session_id: 't1', url: 'https://example.com/', title: 'Example' }

async function opened(more: Partial<FakeTab>) {
  const started = await start({ tabs: [{ ...TAB, ...more }] })
  await started.host.itemPress('tabs', 't1')
  return started
}

describe('control of a tab', () => {
  it('is not offered by an older worker, whose wire stays as it was', async () => {
    const { host } = await opened({})
    expect(exists(host, 'control')).toBe(false)
    expect(JSON.stringify(host.find('screen').props?.wire)).not.toContain('holder')
    expect(callsOf(host, 'browser::zoom')).toEqual([{ session_id: 't1', action: 'read' }])
  })

  it('is taken from the agent, renewed while on screen, and given back', async () => {
    const { host, fake } = await opened({ agent_working: true })
    expect(host.find('control').props?.headline).toBe('The agent is working here')
    const tab = fake.tabs[0]
    fake.overrides['browser::sessions::hold'] = (p) => {
      tab.hold = p.seconds > 0 ? { since_ms: 1, until_ms: 2, yours: true } : undefined
      tab.agent_working = !tab.hold
      return { hold: tab.hold }
    }
    await host.press('control-take')
    await host.tick(1_000)
    expect(host.find('control').props?.headline).toBe('You have control')
    const [taken] = callsOf(host, 'browser::sessions::hold')
    expect(taken).toMatchObject({ session_id: 't1', seconds: 60 })
    // Every tap says who makes it.
    const wire = host.find('screen').props?.wire as { input: { tap: { holder: string } } }
    expect(wire.input.tap.holder).toBe(taken.holder)

    await host.tick(45_000)
    const renewals = callsOf(host, 'browser::sessions::hold').filter((c) => c.renew)
    expect(renewals.length).toBeGreaterThanOrEqual(2)

    await host.press('control-give')
    await host.tick(1_000)
    expect(callsOf(host, 'browser::sessions::hold').at(-1)).toMatchObject({ seconds: 0, holder: taken.holder })
    expect(host.find('control').props?.headline).toBe('The agent is working here')
  })

  it('says that a script of the agent goes on in a tab the person has', async () => {
    const { host } = await opened({ agent_working: true, hold: { since_ms: 1, until_ms: 2, yours: true } })
    expect(host.find('control').props?.headline).toBe("You have control. The agent's last step is still running")
    expect(exists(host, 'control-give')).toBe(true)
  })

  it('only looks on while somebody else has it', async () => {
    const { host } = await opened({ agent_working: false, hold: { since_ms: 1, until_ms: 2, yours: false } })
    expect(host.find('control').props?.headline).toBe('Somebody else has control')
    expect(exists(host, 'control-take')).toBe(false)
    expect(host.find('screen').props?.mode).toBe('view')
  })

  it('says in plain words that a tab is being closed', async () => {
    const { host, fake } = await opened({ agent_working: false })
    fake.overrides['browser::sessions::hold'] = () => {
      throw Object.assign(
        new Error(
          'handler error: busy: this tab is being closed, or the data of its browser profile is being cleared.',
        ),
        { code: 'invocation_failed' },
      )
    }
    await host.press('control-take')
    await host.tick(1_000)
    expect(host.toasts.at(-1)).toEqual({
      text: 'This tab is being closed, or its profile cleared. Try again in a moment',
      kind: 'error',
    })
    expect(host.find('control').props?.headline).toBe('Watching')
  })

  it('gives the tab back with the answer to the agent, and answers it itself too', async () => {
    const { host } = await opened({
      agent_working: false,
      hold: { since_ms: 1, until_ms: 2, yours: true },
      handoffs: [{ handoff_id: 'h1', instructions: 'Sign in', confirm_label: 'Done', timestamp: 1 }],
    })
    await host.press('handoff-done')
    await host.tick(1_000)
    expect(callsOf(host, 'browser::sessions::hold').some((c) => c.seconds === 0)).toBe(true)
    // The tab may have been lost meanwhile: then only this reaches the agent.
    expect(callsOf(host, 'browser::handoff::confirm')).toEqual([{ session_id: 't1', handoff_id: 'h1' }])
  })

  it('offers more time only while the agent waits longer', async () => {
    const now = Date.now()
    const asked = (last: number) => ({
      handoffs: [
        { handoff_id: 'h1', instructions: 'Sign in', timestamp: now, until_ms: now + 600_000, last_ms: now + last },
      ],
    })
    const longer = await opened(asked(870_000))
    expect(exists(longer.host, 'handoff-extend')).toBe(true)
    const over = await opened(asked(600_000))
    expect(exists(over.host, 'handoff-extend')).toBe(false)
    expect(exists(over.host, 'handoff-done')).toBe(true)
  })
})
