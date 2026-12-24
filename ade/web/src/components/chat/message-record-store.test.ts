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
/** The page is loaded anew, and finds this draft. */
const reload = (text = '') => {
  forgetMessageRecordsForTests()
  const chat = messageRecordsOf('s')
  const composer = { text, attachments: [] }
  return { chat, loaded: chat.change({ kind: 'draft-loaded', composer }) }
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
    const { chat, loaded } = reload()
    expect(loaded.composer).toBeUndefined()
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
    const step = reload().chat.change({ ...refused, sure: true })
    expect(step.composer).toBeUndefined()
    expect(step.returned).toEqual([])
  })

  it.each([
    ['lost with the page: it comes back', '', 'the plums'],
    ['there after all: it does not come twice', 'the plums', undefined],
  ])('a copy whose draft was not saved, %s', (_what, text, after) => {
    send()
    messageRecordsOf('s').change({ ...refused, sure: true })
    const { chat, loaded } = reload(text)
    expect(loaded.composer?.text).toBe(after)
    expect(messagesToAsk(chat.get())).toEqual([])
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
    const { chat, loaded } = reload('the plums')
    expect(loaded.arrivedAfterAll).toEqual([{ id: '1', is: 'copy' }])
    expect(chat.get()).toEqual([])
  })

  it('nothing is asked once the draft was saved without them', () => {
    send()
    messageRecordsOf('s').change({ kind: 'draft-saved' })
    messageRecordsOf('s').change(inChat(''))
    expect(reload().chat.get()).toEqual([])
  })

  it('the first one arrives while nobody knows about the second: said', () => {
    send()
    messageRecordsOf('s').change({ ...refused, sure: true })
    send('2')
    const { arrivedAfterAll } = reload().chat.change({
      kind: 'received',
      ids: ['1'],
      composer: empty,
    })
    expect(arrivedAfterAll).toEqual([{ id: '1', is: 'twice' }])
  })

  it('two equal messages, both refused: both come back', () => {
    send('1')
    send('2')
    const { chat } = reload()
    const first = chat.change({ ...refused, sure: true })
    const composer = first.composer ?? empty
    const second = chat.change({ ...refused, id: '2', sure: true, composer })
    expect(second.composer?.text).toBe('the plums\n\nthe plums')
  })

  it('two equal messages, one copy saved: the other comes back too', () => {
    send('1')
    send('2')
    messageRecordsOf('s').change({ ...refused, sure: true })
    messageRecordsOf('s').change({ kind: 'draft-saved' })
    const composer = { text: 'the plums', attachments: [] }
    messageRecordsOf('s').change({ ...refused, id: '2', sure: true, composer })
    const { loaded } = reload('the plums')
    expect(loaded.composer?.text).toBe('the plums\n\nthe plums')
    expect(loaded.returned).toEqual([{ id: '2', sure: true, lostFiles: [] }])
  })

  it('reworded, and both taken back: both come back', () => {
    const files = [{ ...file, attachmentId: 'srv-1' }]
    const chat = messageRecordsOf('s')
    send('1', files)
    chat.change(refused)
    chat.change({
      kind: 'sent',
      message: { id: '2', text: 'these plums', attachments: files },
      fromComposer: true,
    })
    chat.change({ kind: 'received', ids: ['1', '2'], composer: empty })
    const messages = ['1', '2'].map((id) => ({
      id,
      text: '',
      attachments: [],
      sure: true,
    }))
    chat.change({ kind: 'taken-back', messages, composer: empty })
    const { composer } = reload().loaded
    expect(composer?.text).toBe('the plums\n\nthese plums')
    expect(composer?.attachments).toHaveLength(1)
  })

  it('a stored file that left with a removed message is not lost', () => {
    const files = [{ ...file, attachmentId: 'srv-1', file: undefined }]
    send('1', files)
    messageRecordsOf('s').change(refused)
    messageRecordsOf('s').change({ kind: 'draft-saved' })
    const { chat } = reload('the plums')
    send('2', files)
    chat.change({ kind: 'received', ids: ['1', '2'], composer: empty })
    chat.change({ kind: 'removed', id: '2' })
    const messages = [{ id: '1', text: '', attachments: [], sure: true }]
    const step = chat.change({ kind: 'taken-back', messages, composer: empty })
    expect(step.composer?.attachments).toMatchObject([
      { attachmentId: 'srv-1' },
    ])
    expect(step.returned).toEqual([{ id: '1', sure: true, lostFiles: [] }])
  })

  it('what is settled is not asked about at every reload', () => {
    send()
    reload().chat.change({ kind: 'received', ids: ['1'], composer: empty })
    messageRecordsOf('s').change({ kind: 'draft-saved' })
    expect(messagesToAsk(reload().chat.get())).toEqual([])
  })

  it('a stored file of such a copy comes back with it', () => {
    send('1', [{ ...file, attachmentId: 'srv-1' }])
    messageRecordsOf('s').change({ ...refused, sure: true })
    const step = reload().loaded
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
    const step = reload().chat.change({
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

it('a reading that says nothing new tells nobody', () => {
  send()
  const received = (id: string) =>
    messageRecordsOf('s').change({
      kind: 'received',
      ids: [id],
      composer: empty,
    })
  received('1')
  messageRecordsOf('s').change({ kind: 'draft-saved' })
  const heard = vi.fn()
  const off = messageRecordsOf('s').subscribe(heard)
  received('1')
  received('unknown')
  messageRecordsOf('s').change({ kind: 'draft-saved' })
  off()
  expect(heard).not.toHaveBeenCalled()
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
