// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { getIiiClient } from '@/lib/iii-client'
import { entrySegments } from '@/lib/sessions/entry-mapper'
import { Message } from './Message'

vi.mock('@/lib/iii-client', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  getIiiClient: vi.fn(),
}))

const call = vi.fn()
let container: HTMLDivElement
let root: Root

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  call.mockReset()
  vi.mocked(getIiiClient).mockResolvedValue({ call } as never)
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})

afterEach(async () => {
  await act(async () => root.unmount())
  container.remove()
  vi.unstubAllGlobals()
})

const done = {
  message: 'Handed over from Codex to OpenCode.',
  from: 'acp-codex',
  to: 'acp-opencode',
  now: 'acp-opencode',
  state: 'done',
  old_agent: {
    name: 'Codex',
    model: { id: 'gpt-6-astra', name: 'GPT-6 Astra' },
    account: 'Work',
  },
  new_agent: {
    name: 'OpenCode',
    model: { id: 'opencode/big-pickle', name: 'Big Pickle' },
  },
  earlier: { messages: 42, calls: 1, left_out: 6, before_entry_id: 'e_1f' },
}

/** One entry as the transcript brings it, drawn as the chat draws it. */
async function show(
  details: Record<string, unknown>,
  { type = 'harness_switch', sessionId = 's-1' as string | undefined } = {},
) {
  const [message] = entrySegments({
    entry_id: 'e_switch_1',
    message: {
      role: 'custom',
      custom_type: type,
      content: [],
      details,
      timestamp: 1,
    },
  })
  await act(async () =>
    root.render(<Message message={message} sessionId={sessionId} />),
  )
}

const line = () => {
  const found = container.querySelector<HTMLButtonElement>(
    '[data-handover] button[aria-controls]',
  )
  if (!found) throw new Error('no handover line')
  return found
}
const button = (label: string) =>
  [...container.querySelectorAll('button')].find((b) => b.textContent === label)
const press = (target?: HTMLElement) => act(async () => target?.click())
const text = () => container.textContent?.replace(/\s+/g, ' ') ?? ''

describe('the line of a handover', () => {
  it('names both agents with model and account, on a button that opens', async () => {
    await show(done)
    expect(line().textContent?.replace(/\s+/g, ' ').trim()).toBe(
      'Handed over from Codex · GPT-6 Astra · account Work to OpenCode · Big Pickle',
    )
    expect(line().querySelectorAll('[data-logo]')).toHaveLength(2)
    expect(line().getAttribute('aria-expanded')).toBe('false')
    expect(text()).not.toContain('42 messages')

    await press(line())
    expect(line().getAttribute('aria-expanded')).toBe('true')
    const details = document.getElementById(
      line().getAttribute('aria-controls') ?? '',
    )
    expect(details?.hidden).toBe(false)
    expect(details?.textContent).toContain('OpenCode got42 messages and 1 call')
    expect(details?.textContent).toContain('Left out for size6 items')
  })

  it('stays open while it goes from handing over to done', async () => {
    await show({ ...done, state: 'handing_over', earlier: undefined })
    expect(line().textContent).toContain('Handing over')
    expect(container.querySelector('[aria-busy], .animate-spin')).toBeNull()
    await press(line())
    expect(text()).toContain('Done once OpenCode has read the earlier messages')
    await show(done)
    expect(line().textContent).toContain('Handed over')
    expect(text()).toContain('42 messages')
    expect(text()).not.toContain('Done once')
  })

  it('says why it failed and who got the chat, without opening', async () => {
    await show({
      ...done,
      state: 'failed',
      earlier: undefined,
      reason: 'OpenCode is signed out',
      message: 'It gets the earlier messages with the next message.',
    })
    expect(line().textContent).toContain('Handover failed')
    expect(text()).toContain(
      'OpenCode is signed out. The chat went to OpenCode.',
    )
    await press(line())
    expect(text()).toContain('It gets the earlier messages with the next')
  })

  it('says that the chat stayed, or that nobody knows', async () => {
    const failed = { ...done, state: 'failed', reason: 'It did not let go.' }
    const type = 'harness_switch_failed'
    await show({ ...failed, now: 'acp-codex' }, { type })
    expect(text()).toContain('It did not let go. The chat stayed with Codex.')
    await show({ ...failed, now: undefined }, { type })
    expect(text()).toContain(
      'It is not known whether the chat is with Codex or OpenCode',
    )
  })

  it('lists what stayed with iii and that approvals ended', async () => {
    await show({
      ...done,
      from: 'iii',
      old_agent: { name: 'iii', profile: 'Reviewer' },
      left_behind: ['profile', 'skills'],
      approvals_ended: true,
    })
    await press(line())
    expect(text()).toContain('Stayed with iiithe profile Reviewer, the skills')
    expect(text()).toContain('always allowed in this chat has ended')
  })

  it('names a model by its id when nobody sent a name', async () => {
    for (const [id, name] of [
      ['claude-opus-5-6', 'Opus 5.6'],
      ['claude-sonnet-4-5-20250929', 'Sonnet 4.5'],
      ['gpt-6-astra', 'GPT-6 Astra'],
      ['opencode/big-pickle', 'Big Pickle'],
    ]) {
      await show({ ...done, new_agent: { name: 'OpenCode', model: { id } } })
      expect(line().textContent).toContain(`OpenCode · ${name}`)
    }
  })

  it('says "got" only once the agent has read it', async () => {
    const { message: _, ...rest } = done
    for (const state of ['handing_over', 'failed']) {
      await act(async () => root.render(null))
      await show({ ...rest, state })
      await press(line())
      expect(text()).toContain('Given to OpenCode42 messages')
      expect(text()).not.toContain('OpenCode got')
      expect(text()).not.toContain('with a message from you')
    }
  })

  it('leaves it to the harness to say that nothing came before', async () => {
    const message = 'Handed over. There was nothing earlier to hand over.'
    const earlier = { messages: 0, calls: 0, left_out: 0, before_entry_id: 'e' }
    await show({ ...done, message, earlier })
    await press(line())
    expect(text()).toContain(message)
    expect(text()).not.toContain('0 messages')
    expect(button('Show the text')).toBeUndefined()
  })

  it('draws an old, a copied and an unknown entry as before', async () => {
    const { from, to } = done
    for (const more of [
      {},
      { message: 'The chat went from Codex to OpenCode.' },
      { state: 'pondering' },
    ]) {
      await show({ from, to, ...more })
      expect(container.querySelector('[data-handover]')).toBeNull()
      expect(
        container.querySelector('[data-harness-switch]')?.textContent,
      ).toBe('Switched from Codex to OpenCode')
    }
  })
})

describe('the text the new agent got', () => {
  it('is read only when asked for', async () => {
    call.mockResolvedValue({
      text: 'Person: fix it',
      messages: 42,
      calls: 1,
      omitted: { count: 6 },
    })
    await show(done)
    await press(line())
    expect(call).not.toHaveBeenCalled()
    await press(button('Show the text'))
    expect(call).toHaveBeenCalledWith('harness::handoff::render', {
      session_id: 's-1',
      before_entry_id: 'e_1f',
    })
    expect(container.querySelector('[data-handover-text]')?.textContent).toBe(
      'Person: fix it',
    )
    expect(text()).not.toContain('Put together again')
    await press(button('Hide the text'))
    expect(container.querySelector('[data-handover-text]')).toBeNull()
  })

  it('says when it is another cut than the agent got', async () => {
    call.mockResolvedValue({ text: 'x', messages: 2, calls: 0, omitted: null })
    await show(done)
    await press(line())
    await press(button('Show the text'))
    expect(text()).toContain(
      'not the same as what OpenCode was given: 2 messages and 0 calls, 0 items left out.',
    )
  })

  it('says nothing of the cut when the harness doesn’t', async () => {
    call.mockResolvedValue({ text: 'Person: fix it', omitted: null })
    await show(done)
    await press(line())
    await press(button('Show the text'))
    expect(text()).toContain('Person: fix it')
    expect(text()).not.toContain('Put together again')
  })

  it('says why it could not be read, and can be asked again', async () => {
    call.mockRejectedValueOnce(new Error('no such entry'))
    await show(done)
    await press(line())
    await press(button('Show the text'))
    expect(container.querySelector('[role="alert"]')?.textContent).toContain(
      'no such entry',
    )
    call.mockResolvedValue(null)
    await press(button('Try again'))
    expect(text()).toContain('There is no text to show.')
  })

  it('is not offered without an entry to read before, or a chat', async () => {
    await show({ ...done, earlier: { ...done.earlier, before_entry_id: '' } })
    await press(line())
    expect(text()).toContain('42 messages')
    expect(button('Show the text')).toBeUndefined()
    await act(async () => root.render(null))
    await show(done, { sessionId: '' })
    await press(line())
    expect(button('Show the text')).toBeUndefined()
  })
})
