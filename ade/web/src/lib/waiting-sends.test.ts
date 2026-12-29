import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { chatWentOn } from './chat-went-on'
import { engineReturned, setConnectionGone } from './engine-return'
import {
  changeWaitingSend,
  editWaitingSend,
  forgetWaitingSends,
  type NewWaitingSend,
  noteWaitingEdit,
  removeWaitingSend,
  resetWaitingSendsForTests,
  type SendOutcome,
  sendWaitingAnyway,
  waitForConnection,
  waitingSends,
} from './waiting-sends'

vi.mock('./chat-went-on', () => ({ chatWentOn: vi.fn() }))

const settle = () => new Promise((resolve) => setTimeout(resolve, 0))
let sent: string[]
let outcomes: Record<string, SendOutcome>

function write(id: string, more: Partial<NewWaitingSend> = {}) {
  waitForConnection({
    id,
    conversationId: 's',
    text: id,
    attachments: [],
    seen: 'e_last',
    known: ['e_last'],
    newChat: false,
    send: async ({ text }) => {
      sent.push(text)
      return outcomes[id] ?? 'sent'
    },
    ...more,
  })
}
async function comeBack() {
  setConnectionGone(false)
  engineReturned()
  await settle()
}
const rows = () => waitingSends('s').map(({ id, stays }) => [id, stays])

beforeEach(() => {
  sent = []
  outcomes = {}
  vi.mocked(chatWentOn).mockReset().mockResolvedValue('no')
  setConnectionGone(true)
})
afterEach(() => {
  resetWaitingSendsForTests()
  setConnectionGone(false)
})

it('sends what waited once it is back: each once, in order', async () => {
  write('plums')
  write('pears')
  await settle()
  expect(sent).toEqual([])
  expect(rows()).toEqual([
    ['plums', undefined],
    ['pears', undefined],
  ])
  await comeBack()
  expect(sent).toEqual(['plums', 'pears'])
  expect(rows()).toEqual([])
  engineReturned()
  await settle()
  expect(sent).toHaveLength(2)
})

it('sends the next one only once the harness has the one before it', async () => {
  let arrived: (outcome: SendOutcome) => void = () => {}
  const follows = vi.fn()
  write('plums', {
    send: () =>
      new Promise((resolve) => {
        arrived = resolve
      }),
  })
  write('pears', {
    send: async (_content, isNext) => {
      follows(isNext)
      return 'sent'
    },
  })
  await comeBack()
  expect(follows).not.toHaveBeenCalled()
  // Nothing about the one that is on its way can be changed.
  expect(removeWaitingSend('s', 'plums')).toBe(false)
  arrived('sent')
  await settle()
  expect(follows).toHaveBeenCalledExactlyOnceWith(true)
  // The first one is no news for the second.
  expect(vi.mocked(chatWentOn).mock.lastCall?.[2]).toContain('plums')
})

it.each([
  ['yes', 'wentOn'],
  ['unknown', 'unknown'],
] as const)(
  'stays when the answer is %s, until the person sends it',
  async (answer, why) => {
    vi.mocked(chatWentOn).mockResolvedValue(answer)
    write('plums')
    write('pears')
    await comeBack()
    expect(sent).toEqual([])
    expect(rows()).toEqual([
      ['plums', why],
      ['pears', undefined],
    ])
    vi.mocked(chatWentOn).mockResolvedValue('no')
    sendWaitingAnyway('s', 'plums')
    await settle()
    expect(sent).toEqual(['plums', 'pears'])
  },
)

it('asks again after the next break when nobody could tell', async () => {
  vi.mocked(chatWentOn).mockResolvedValueOnce('unknown')
  write('plums')
  await comeBack()
  setConnectionGone(true)
  await comeBack()
  expect(sent).toEqual(['plums'])
})

it('goes on waiting when the connection goes again while it is asked', async () => {
  vi.mocked(chatWentOn).mockImplementationOnce(async () => {
    setConnectionGone(true)
    return 'unknown'
  })
  write('plums')
  await comeBack()
  expect(sent).toEqual([])
  expect(rows()).toEqual([['plums', undefined]])
  await comeBack()
  expect(sent).toEqual(['plums'])
})

it('goes on waiting when it never left the page', async () => {
  outcomes.plums = 'notConnected'
  write('plums', {
    send: async () => {
      sent.push('tried')
      if (sent.length > 1) return 'sent'
      setConnectionGone(true)
      return 'notConnected'
    },
  })
  write('pears')
  await comeBack()
  expect(sent).toEqual(['tried'])
  await comeBack()
  expect(sent).toEqual(['tried', 'tried', 'pears'])
})

it('lets nothing overtake one that is back in the message box', async () => {
  outcomes.plums = 'back'
  write('plums')
  write('pears')
  await comeBack()
  expect(sent).toEqual(['plums'])
  expect(rows()).toEqual([['pears', 'behind']])
  // Not after the next break either.
  setConnectionGone(true)
  await comeBack()
  expect(sent).toEqual(['plums'])
})

it('does not ask about a chat that is only here, and does for the next one', async () => {
  write('plums', { newChat: true, seen: null })
  write('pears', { newChat: true, seen: null })
  await comeBack()
  expect(sent).toEqual(['plums', 'pears'])
  expect(chatWentOn).toHaveBeenCalledOnce()
})

it('sends other chats although one stays', async () => {
  vi.mocked(chatWentOn).mockImplementation(async (id) =>
    id === 's' ? 'yes' : 'no',
  )
  write('plums')
  write('pears', { conversationId: 'other' })
  await comeBack()
  expect(sent).toEqual(['pears'])
})

describe('changed while it waits', () => {
  it('goes out with its new words, in its place', async () => {
    const onChange = vi.fn()
    write('plums', { onChange })
    write('pears')
    expect(editWaitingSend('s', 'plums', true)).toBe(true)
    changeWaitingSend('s', 'plums', { text: 'two plums', attachments: [] })
    expect(onChange).toHaveBeenLastCalledWith({
      text: 'two plums',
      attachments: [],
    })
    await comeBack()
    expect(sent).toEqual(['two plums', 'pears'])
  })

  it('holds the queue up while it is open, and goes after that', async () => {
    write('plums')
    write('pears')
    editWaitingSend('s', 'plums', true)
    await comeBack()
    expect(sent).toEqual([])
    editWaitingSend('s', 'plums', false)
    await settle()
    expect(sent).toEqual(['plums', 'pears'])
  })

  it('does not go out when it is opened while the chat is being asked', async () => {
    vi.mocked(chatWentOn).mockImplementationOnce(async () => {
      editWaitingSend('s', 'plums', true)
      return 'no'
    })
    write('plums')
    await comeBack()
    expect(sent).toEqual([])
  })

  it('stays when the person left in the middle of it', async () => {
    write('plums')
    editWaitingSend('s', 'plums', true)
    changeWaitingSend('s', 'plums', { text: 'two pl', attachments: [] }, true)
    await comeBack()
    expect(sent).toEqual([])
    expect(rows()).toEqual([['plums', 'edited']])
  })

  it('has a reload bring the words typed so far, and the old ones after a Cancel', () => {
    const onChange = vi.fn()
    write('plums', { onChange })
    noteWaitingEdit('s', 'plums', { text: 'not open', attachments: [] })
    expect(onChange).not.toHaveBeenCalled()
    editWaitingSend('s', 'plums', true)
    noteWaitingEdit('s', 'plums', { text: 'two pl', attachments: [] })
    expect(onChange).toHaveBeenLastCalledWith({
      text: 'two pl',
      attachments: [],
    })
    editWaitingSend('s', 'plums', false)
    expect(onChange).toHaveBeenLastCalledWith({
      text: 'plums',
      attachments: [],
    })
  })
})

it('is gone when it is taken out, or its chat deleted', async () => {
  const onRemove = vi.fn()
  write('plums', { onRemove })
  write('pears', { onRemove })
  write('figs', { onRemove })
  expect(removeWaitingSend('s', 'pears')).toBe(true)
  forgetWaitingSends('s')
  expect(onRemove).toHaveBeenCalledTimes(3)
  await comeBack()
  expect(sent).toEqual([])
})
