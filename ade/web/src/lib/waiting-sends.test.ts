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
  sendStarts,
  sendWaitingAnyway,
  stopWaitingSends,
  waitForConnection,
  waitingSends,
} from './waiting-sends'

vi.mock('./chat-went-on', () => ({ chatWentOn: vi.fn() }))

const settle = () => new Promise((resolve) => setTimeout(resolve, 0))
let sent: string[]
let outcomes: Record<string, SendOutcome>

function write(id: string, more: Partial<NewWaitingSend> = {}) {
  const conversationId = more.conversationId ?? 's'
  const { place, settled } = sendStarts(conversationId, id)
  const message: NewWaitingSend = {
    id,
    conversationId,
    place,
    text: id,
    attachments: [],
    seen: 'e_last',
    known: ['e_last'],
    newChat: false,
    send: async ({ text }) => {
      sent.push(text)
      return outcomes[id] ?? 'sent'
    },
  }
  // Not spread: one can say anew each time whether its chat is new.
  Object.defineProperties(message, Object.getOwnPropertyDescriptors(more))
  waitForConnection(message)
  settled('notConnected')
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

describe('beside what went out without waiting', () => {
  it('waits for one whose answer was lost, and stays when that one comes back', async () => {
    setConnectionGone(false)
    engineReturned()
    const first = sendStarts('s', 'plums')
    const second = sendStarts('s', 'figs')
    setConnectionGone(true)
    write('pears')
    await comeBack()
    expect(sent).toEqual([])
    expect(waitingSends('s')[0].waitsForOther).toBe(true)
    first.settled('sent')
    await settle()
    expect(sent).toEqual([])
    second.settled('back')
    await settle()
    expect(sent).toEqual([])
    expect(rows()).toEqual([['pears', 'behind']])
  })

  it('takes the place of its send when it turns out late that it never left', async () => {
    const upload = sendStarts('s', 'plums')
    write('pears')
    waitForConnection({
      id: 'plums',
      conversationId: 's',
      place: upload.place,
      text: 'plums',
      attachments: [],
      seen: 'e_last',
      known: [],
      newChat: false,
      send: async () => {
        sent.push('plums')
        return 'sent'
      },
    })
    upload.settled('notConnected')
    await comeBack()
    expect(sent).toEqual(['plums', 'pears'])
  })
})

it('forgets "Send it" when the connection goes again before it left', async () => {
  vi.mocked(chatWentOn).mockResolvedValue('yes')
  outcomes.plums = 'notConnected'
  write('plums', {
    send: async () => {
      sent.push('tried')
      setConnectionGone(true)
      return 'notConnected'
    },
  })
  await comeBack()
  sendWaitingAnyway('s', 'plums')
  await settle()
  expect(sent).toEqual(['tried'])
  await comeBack()
  expect(sent).toEqual(['tried'])
  expect(rows()).toEqual([['plums', 'wentOn']])
})

it('sends nothing by itself after a Stop', async () => {
  vi.mocked(chatWentOn).mockImplementationOnce(async () => {
    stopWaitingSends('s')
    return 'no'
  })
  write('plums')
  write('pears')
  await comeBack()
  expect(sent).toEqual([])
  expect(rows()).toEqual([
    ['plums', 'stopped'],
    ['pears', 'stopped'],
  ])
})

it('sends nothing by itself to an engine that was started anew', async () => {
  write('plums')
  write('pears')
  editWaitingSend('s', 'plums', true)
  // The page is about to reload: nobody says that the same engine is back.
  setConnectionGone(false)
  editWaitingSend('s', 'plums', false)
  await settle()
  expect(sent).toEqual([])
  // They kept it from that, and send it themselves.
  expect(rows()[0]).toEqual(['plums', 'unknown'])
  sendWaitingAnyway('s', 'plums')
  await settle()
  expect(sent).toEqual(['plums'])
  expect(rows()).toEqual([['pears', 'unknown']])
})

it('a Stop also reaches one that is on its way, until it has left', async () => {
  let goOn: () => void = () => {}
  write('plums', {
    send: async (_content, _follows, cut) => {
      await new Promise<void>((resolve) => {
        goOn = resolve
      })
      return cut() === 'stopped' ? 'stopped' : 'sent'
    },
  })
  write('pears')
  await comeBack()
  stopWaitingSends('s')
  goOn()
  await settle()
  expect(sent).toEqual([])
  expect(rows()).toEqual([
    ['plums', 'stopped'],
    ['pears', 'stopped'],
  ])
})

it('one that was stopped on its way stays, also when only the connection kept it', async () => {
  write('plums', {
    send: async () => {
      stopWaitingSends('s')
      setConnectionGone(true)
      return 'notConnected'
    },
  })
  await comeBack()
  await comeBack()
  expect(rows()).toEqual([['plums', 'stopped']])
})

it('one on its way hears of another break', async () => {
  const cuts: unknown[] = []
  write('plums', {
    send: async (_content, _follows, cut) => {
      cuts.push(cut())
      setConnectionGone(true)
      cuts.push(cut())
      return 'notConnected'
    },
  })
  await comeBack()
  expect(cuts).toEqual([null, 'broke'])
  expect(rows()).toEqual([['plums', undefined]])
})

// Prevents: a message sent to an engine that was started anew, because the look at the chat
// began before the second break and ended after it.
it('sends nothing on an answer from before a break after which nobody says it is back', async () => {
  let answer: (went: 'no') => void = () => {}
  vi.mocked(chatWentOn).mockReturnValueOnce(
    new Promise((resolve) => {
      answer = resolve
    }),
  )
  write('plums')
  await comeBack()
  setConnectionGone(true)
  setConnectionGone(false)
  answer('no')
  await settle()
  expect(sent).toEqual([])
  expect(rows()).toEqual([['plums', 'unknown']])
})

it('a new chat whose session a try has made is looked at like any other', async () => {
  let isNew = true
  let tries = 0
  write('plums', {
    get newChat() {
      return isNew
    },
    send: async () => {
      tries += 1
      if (tries > 1) return 'sent'
      isNew = false
      setConnectionGone(true)
      return 'notConnected'
    },
  } as Partial<NewWaitingSend>)
  await comeBack()
  expect(chatWentOn).not.toHaveBeenCalled()
  vi.mocked(chatWentOn).mockResolvedValue('unknown')
  await comeBack()
  expect(tries).toBe(1)
  expect(rows()).toEqual([['plums', 'unknown']])
})

it('one that was left half-changed goes on once it is finished', async () => {
  write('plums')
  changeWaitingSend('s', 'plums', { text: 'two pl', attachments: [] }, true)
  await comeBack()
  editWaitingSend('s', 'plums', true)
  changeWaitingSend('s', 'plums', { text: 'two plums', attachments: [] })
  await settle()
  expect(sent).toEqual(['two plums'])
})

it('one whose files were still on their way is no news for the next', async () => {
  setConnectionGone(false)
  engineReturned()
  const upload = sendStarts('s', 'plums')
  setConnectionGone(true)
  write('pears')
  await comeBack()
  upload.settled('sent')
  await settle()
  expect(sent).toEqual(['pears'])
  expect(vi.mocked(chatWentOn).mock.lastCall?.[2]).toContain('plums')
})

it('asks again when the answer is from before another break', async () => {
  let answer: (went: 'unknown') => void = () => {}
  vi.mocked(chatWentOn).mockReturnValueOnce(
    new Promise((resolve) => {
      answer = resolve
    }),
  )
  write('plums')
  await comeBack()
  setConnectionGone(true)
  await comeBack()
  answer('unknown')
  await settle()
  expect(sent).toEqual(['plums'])
})

describe('"Send it" for one behind another that is on its way', () => {
  let arrived: (outcome: SendOutcome) => void
  beforeEach(async () => {
    vi.mocked(chatWentOn).mockResolvedValue('yes')
    write('plums', {
      send: () => {
        sent.push('plums')
        return new Promise((resolve) => {
          arrived = resolve
        })
      },
    })
    write('pears')
    await comeBack()
    stopWaitingSends('s')
    sendWaitingAnyway('s', 'plums')
    await settle()
    sendWaitingAnyway('s', 'pears')
    expect(rows().map(([id]) => id)).toEqual(['plums', 'pears'])
  })

  it('goes after it', async () => {
    arrived('sent')
    await settle()
    expect(sent).toEqual(['plums', 'pears'])
  })

  it('does not outlive a Stop', async () => {
    stopWaitingSends('s')
    arrived('sent')
    await settle()
    expect(sent).toEqual(['plums'])
  })

  it('does not outlive a break', async () => {
    setConnectionGone(true)
    arrived('sent')
    await settle()
    await comeBack()
    expect(sent).toEqual(['plums'])
    expect(rows()).toEqual([['pears', 'wentOn']])
  })
})
