// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Attachment } from '@/types/chat'
import { messagesToAsk } from './message-record'
import {
  forgetMessageRecordsForTests,
  messageRecordsOf,
} from './message-record-store'

const KEY = 'iii.chat.messages.s'
const file: Attachment = {
  id: 'a',
  name: 'plan.txt',
  size: 3,
  type: 'text/plain',
  offset: 4,
  file: new File(['abc'], 'plan.txt'),
  dataUrl: 'data:,',
}
const empty = { text: '', attachments: [] }
const send = (id = '1', attachments: Attachment[] = []) =>
  messageRecordsOf('s').change({
    kind: 'sent',
    message: { id, text: 'the plums', attachments },
    fromComposer: true,
  })
const reload = () => {
  forgetMessageRecordsForTests()
  return messageRecordsOf('s')
}

beforeEach(() => {
  window.sessionStorage.clear()
  forgetMessageRecordsForTests()
})
afterEach(() => {
  vi.restoreAllMocks()
})

describe('after a reload', () => {
  it('what was on its way is unsure, and comes back when it did not arrive', () => {
    send()
    const chat = reload()
    expect(messagesToAsk(chat.get())).toHaveLength(1)
    const step = chat.change({
      kind: 'not-sent',
      id: '1',
      sure: true,
      composer: empty,
    })
    expect(step.composer?.text).toBe('the plums')
  })

  const refused = {
    kind: 'not-sent',
    id: '1',
    sure: false,
    composer: empty,
  } as const

  it('what came back before does not come back again', () => {
    send()
    messageRecordsOf('s').change(refused)
    messageRecordsOf('s').change({ kind: 'draft-saved' })
    const step = reload().change({ ...refused, sure: true })
    expect(step.composer).toBeUndefined()
    expect(step.returned).toEqual([])
  })

  it.each([
    ['lost with the page: it comes back', '', 'the plums'],
    ['there after all: it does not come twice', 'the plums', undefined],
  ])('a copy whose draft was not saved, %s', (_what, text, after) => {
    send()
    messageRecordsOf('s').change({ ...refused, sure: true })
    const chat = reload()
    expect(messagesToAsk(chat.get())).toHaveLength(1)
    const composer = { text, attachments: [] }
    const step = chat.change({ ...refused, sure: true, composer })
    expect(step.composer?.text).toBe(after)
  })

  const inChat = (text: string) =>
    ({
      kind: 'in-chat',
      ids: ['1'],
      composer: { text, attachments: [] },
    }) as const

  it('words that are in the chat and still in the old draft are said', () => {
    send()
    messageRecordsOf('s').change(inChat(''))
    const chat = reload()
    expect(messagesToAsk(chat.get())).toHaveLength(1)
    expect(chat.change(inChat('the plums')).arrivedAfterAll).toEqual([
      { id: '1', is: 'copy' },
    ])
    expect(chat.get()).toEqual([])
  })

  it('nothing is asked once the draft was saved without them', () => {
    send()
    messageRecordsOf('s').change({ kind: 'draft-saved' })
    messageRecordsOf('s').change(inChat(''))
    expect(reload().get()).toEqual([])
  })

  it('the first one arrives while nobody knows about the second: said', () => {
    send()
    messageRecordsOf('s').change({ ...refused, sure: true })
    send('2')
    const { arrivedAfterAll } = reload().change({
      kind: 'received',
      ids: ['1'],
      composer: empty,
    })
    expect(arrivedAfterAll).toEqual([{ id: '1', is: 'twice' }])
  })

  it('a saved draft with nothing new to it tells nobody', () => {
    send()
    messageRecordsOf('s').change({ kind: 'draft-saved' })
    const heard = vi.fn()
    const off = messageRecordsOf('s').subscribe(heard)
    messageRecordsOf('s').change({ kind: 'draft-saved' })
    off()
    expect(heard).not.toHaveBeenCalled()
  })

  it('a stored file of such a copy comes back with it', () => {
    send('1', [{ ...file, attachmentId: 'srv-1' }])
    messageRecordsOf('s').change({ ...refused, sure: true })
    const step = reload().change({ ...refused, sure: true })
    expect(step.composer?.attachments[0]).toMatchObject({
      attachmentId: 'srv-1',
    })
    expect(step.returned[0].lostFiles).toEqual([])
  })

  it('a stored file is there without its bytes, another one is named', () => {
    send('1', [file, { ...file, id: 'b', name: 'lost.txt' }])
    messageRecordsOf('s').change({
      kind: 'files-stored',
      id: '1',
      stored: new Map([['a', 'srv-1']]),
    })
    expect(window.sessionStorage.getItem(KEY)).not.toContain('data:,')
    const step = reload().change({
      kind: 'not-sent',
      id: '1',
      sure: true,
      composer: empty,
    })
    expect(step.composer?.attachments).toEqual([
      {
        id: 'a',
        name: 'plan.txt',
        size: 3,
        type: 'text/plain',
        offset: 4,
        attachmentId: 'srv-1',
      },
    ])
    expect(step.returned[0].lostFiles).toEqual(['lost.txt'])
  })
})

it('every view of a chat has the same records, and hears of a change', () => {
  const heard = vi.fn()
  const off = messageRecordsOf('s').subscribe(heard)
  send()
  expect(messageRecordsOf('s').get()).toHaveLength(1)
  expect(messageRecordsOf('another').get()).toEqual([])
  off()
  messageRecordsOf('s').change({ kind: 'in-chat', ids: ['1'], composer: empty })
  messageRecordsOf('s').change({ kind: 'draft-saved' })
  expect(heard).toHaveBeenCalledOnce()
  expect(window.sessionStorage).toHaveLength(0)
})

it.each([
  'not json',
  '{}',
  '[{"id":1}]',
  '[{"id":"1","text":"a","state":"?","files":[]}]',
])('reads nothing out of %s', (raw) => {
  window.sessionStorage.setItem(KEY, raw)
  expect(messageRecordsOf('s').get()).toEqual([])
})

it('works without storage', () => {
  vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
    throw new Error('full')
  })
  expect(() => send()).not.toThrow()
  expect(messageRecordsOf('s').get()).toHaveLength(1)
})
