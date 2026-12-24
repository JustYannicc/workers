import { describe, expect, it } from 'vitest'
import type { Attachment } from '@/types/chat'
import { type ComposerContent, standsIn } from './composer-lacks'
import {
  changeMessages,
  type MessageChange,
  type MessageRecord,
  type MessageStep,
  messagesOnTheirWay,
  messagesToAsk,
  SETTLED_KEPT,
} from './message-record'

const file = (id: string, name = 'plan.txt'): Attachment => ({
  id,
  name,
  size: 3,
  type: 'text/plain',
  file: new File(['abc'], name),
})
const names = (files: readonly Attachment[]) => files.map((f) => f.name)
const ids = (rows: readonly { id: string }[]) => rows.map((r) => r.id)

type Without<T> = T extends { composer: ComposerContent }
  ? Omit<T, 'composer'>
  : T

/** A chat with its composer, which takes what each step says. */
function chat() {
  let records: readonly MessageRecord[] = []
  let last: MessageStep = { records, returned: [], arrivedAfterAll: [] }
  const c = {
    text: '',
    files: [] as Attachment[],
    get records() {
      return records
    },
    get last() {
      return last
    },
    state: (id: string) => records.find((r) => r.id === id)?.state,
    does: (change: Without<MessageChange>) => {
      last = changeMessages(records, {
        ...change,
        composer: { text: c.text, attachments: c.files },
      } as MessageChange)
      records = last.records
      if (last.composer) {
        c.text = last.composer.text
        c.files = last.composer.attachments
      }
      return c
    },
    /** Write this, and Enter. */
    sends: (id: string, text: string, attachments: Attachment[] = []) => {
      c.text = ''
      c.files = []
      return c.does({
        kind: 'sent',
        message: { id, text, attachments },
        fromComposer: true,
      })
    },
    /** Enter on what the composer holds. */
    sendsIt: (id: string) => c.sends(id, c.text, c.files),
    notSent: (id: string, sure = true) =>
      c.does({ kind: 'not-sent', id, sure }),
    arrives: (...which: string[]) => c.does({ kind: 'received', ids: which }),
    draftSaved: () => c.does({ kind: 'draft-saved' }),
    inChat: (...which: string[]) => c.does({ kind: 'in-chat', ids: which }),
    allTakenBack: (text: string, ...which: string[]) =>
      c.does({
        kind: 'taken-back',
        messages: which.map((id) => ({
          id,
          text,
          attachments: [],
          sure: true,
        })),
      }),
    takenBack: (id: string, text: string, sure = true) =>
      c.does({
        kind: 'taken-back',
        messages: [{ id, text, attachments: [], sure }],
      }),
  }
  return c
}

describe('a send', () => {
  it('that arrives leaves nothing behind', () => {
    const c = chat().sends('1', 'the plums')
    expect(ids(messagesOnTheirWay(c.records))).toEqual(['1'])
    c.arrives('1')
    expect(messagesOnTheirWay(c.records)).toEqual([])
    expect(c.inChat('1').draftSaved().records).toEqual([])
    expect(c.text).toBe('')
    // The call's own answer is lost, and the harness asked late.
    c.notSent('1')
    expect(c.text).toBe('')
  })

  it('the answer to its call comes after the chat has it: nothing stays', () => {
    const c = chat().sends('1', 'the plums').inChat('1').arrives('1')
    expect(c.draftSaved().records).toEqual([])
  })

  it('that is refused comes back with its files, ahead of newer words', () => {
    const c = chat().sends('1', 'the plums', [file('a')])
    c.text = 'something new'
    c.files = [file('b', 'new.txt')]
    c.notSent('1')
    expect(c.text).toBe('the plums\n\nsomething new')
    expect(names(c.files)).toEqual(['plan.txt', 'new.txt'])
    expect(c.files[1].offset).toBe('the plums\n\n'.length)
    expect(c.last.returned).toEqual([{ id: '1', sure: true, lostFiles: [] }])
  })

  it('that may have arrived comes back too, and is asked about', () => {
    const c = chat().sends('1', 'the plums').notSent('1', false)
    expect(c.text).toBe('the plums')
    expect(c.last.returned).toEqual([{ id: '1', sure: false, lostFiles: [] }])
    expect(ids(messagesToAsk(c.records))).toEqual(['1'])
  })

  it('comes back once, however often it is reported', () => {
    const c = chat().sends('1', 'the plums').notSent('1', false)
    c.text = ''
    c.notSent('1', false).notSent('1')
    expect(c.text).toBe('')
    expect(c.last.returned).toEqual([])
    expect(messagesToAsk(c.records)).toEqual([])
  })

  it('keeps the files that were stored on the way', () => {
    const c = chat().sends('1', 'the plums', [file('a')])
    c.does({ kind: 'files-stored', id: '1', stored: new Map([['a', 'srv']]) })
    c.notSent('1')
    expect(c.files[0].attachmentId).toBe('srv')
  })

  it('removed for good is not brought back', () => {
    const c = chat().sends('1', 'the plums').does({ kind: 'removed', id: '1' })
    expect(c.notSent('1').text).toBe('')
  })
})

describe('late arrivals', () => {
  it('are said while a copy can be sent again, once', () => {
    const c = chat().sends('1', 'the plums').notSent('1').arrives('1')
    expect(c.last.arrivedAfterAll).toEqual([{ id: '1', is: 'copy' }])
    expect(c.inChat('1').last.arrivedAfterAll).toEqual([])
    expect(c.draftSaved().records).toEqual([])
  })

  it('are said for a copy that was reworded and still has the file', () => {
    const c = chat()
      .sends('1', 'read the plan', [file('a')])
      .notSent('1')
    c.text = 'read this plan'
    expect(c.arrives('1').last.arrivedAfterAll).toEqual([
      { id: '1', is: 'copy' },
    ])
  })

  it('are not said when the person has deleted the copy', () => {
    const c = chat().sends('1', 'the plums').notSent('1')
    c.text = 'something else'
    expect(c.arrives('1').last.arrivedAfterAll).toEqual([])
  })

  it('are said when it was sent again: it went out twice', () => {
    const c = chat().sends('1', 'the plums').notSent('1').sendsIt('2')
    c.arrives('2')
    expect(c.arrives('1').last.arrivedAfterAll).toEqual([
      { id: '1', is: 'twice' },
    ])
  })
})

describe('sent again', () => {
  it('and arrived: the first one does not come back', () => {
    const c = chat().sends('1', 'the plums').notSent('1', false).sendsIt('2')
    c.arrives('2').notSent('1')
    expect(c.text).toBe('')
    expect(c.takenBack('1', 'the plums').text).toBe('')
    expect(c.last.returned).toEqual([])
  })

  it.each([
    ['the first', ['1', '2']],
    ['the second', ['2', '1']],
  ])('and both refused, %s first: it is there once', (_which, order) => {
    const c = chat().sends('1', 'the plums').notSent('1', false).sendsIt('2')
    for (const id of order) c.notSent(id)
    expect(c.text).toBe('the plums')
  })

  it('with more words: the later message has all of them', () => {
    const c = chat().sends('1', 'the plums').notSent('1', false)
    c.text += ' and the pears'
    c.sendsIt('2').notSent('2').notSent('1')
    expect(c.text).toBe('the plums and the pears')
  })

  it('and the later one removed: the first still comes back', () => {
    const c = chat().sends('1', 'the plums').notSent('1', false).sendsIt('2')
    c.arrives('1', '2').does({ kind: 'removed', id: '2' })
    c.takenBack('1', 'the plums')
    expect(c.text).toBe('the plums')
    expect(ids(c.last.returned)).toEqual(['1'])
  })

  it('refused, and that copy deleted: the first still comes back', () => {
    const c = chat().sends('1', 'the plums').notSent('1', false).sendsIt('2')
    c.arrives('1').notSent('2')
    c.text = ''
    expect(c.takenBack('1', 'the plums').text).toBe('the plums')
  })

  it('without its file: the file comes back alone', () => {
    const c = chat()
      .sends('1', 'the plums', [file('a')])
      .notSent('1', false)
    c.files = []
    c.sendsIt('2').arrives('1', '2').inChat('2')
    c.takenBack('1', 'the plums')
    expect(c.text).toBe('')
    expect(names(c.files)).toEqual(['plan.txt'])
  })

  it('three times, and all taken back: it is there once', () => {
    const c = chat().sends('1', 'the plums').notSent('1', false).sendsIt('2')
    c.notSent('2', false).sendsIt('3').arrives('1', '2', '3')
    c.allTakenBack('the plums', '1', '2', '3')
    expect(c.text).toBe('the plums')
  })

  /** 1 may have arrived, was sent again as 2, that was refused, and as 3. */
  const chain = () =>
    chat()
      .sends('1', 'the plums')
      .notSent('1', false)
      .sendsIt('2')
      .notSent('2')
      .sendsIt('3')

  it('three times, the last one removed: the first still comes back', () => {
    const c = chain().arrives('1', '3').does({ kind: 'removed', id: '3' })
    c.takenBack('1', 'the plums')
    expect(c.text).toBe('the plums')
    expect(ids(c.last.returned)).toEqual(['1'])
  })

  it('three times, the middle one removed: the last one has the words', () => {
    const c = chain().inChat('3').arrives('2')
    c.does({ kind: 'removed', id: '2' }).notSent('1')
    expect(c.text).toBe('')
    expect(c.takenBack('1', 'the plums').text).toBe('')
  })

  it('three times, the middle one taken back: the last one has the words', () => {
    const c = chat().sends('1', 'the plums').notSent('1').sendsIt('2')
    c.notSent('2', false).arrives('2')
    c.text += ' and the pears'
    c.sendsIt('3').takenBack('2', 'the plums').arrives('1')
    expect(c.takenBack('1', 'the plums').text).toBe('')
    expect(c.notSent('3').text).toBe('the plums and the pears')
  })

  it('arrived after its own copy came back: it has the words all the same', () => {
    const c = chat().sends('1', 'the plums').notSent('1', false).sendsIt('2')
    c.notSent('2', false).inChat('2')
    c.text = ''
    expect(c.takenBack('1', 'the plums').text).toBe('')
  })

  it('and that one refused: the first arriving late is no second time yet', () => {
    const c = chat().sends('1', 'the plums').notSent('1').sendsIt('2')
    expect(c.notSent('2').arrives('1').last.arrivedAfterAll).toEqual([
      { id: '1', is: 'copy' },
    ])
  })

  it('a file that came back alone comes back once', () => {
    const c = chat()
      .sends('1', 'the plums', [file('a')])
      .notSent('1', false)
    c.files = []
    c.sendsIt('2').arrives('1', '2')
    c.takenBack('1', 'the plums', false).takenBack('1', 'the plums')
    expect(c.text).toBe('')
    expect(names(c.files)).toEqual(['plan.txt'])
  })

  it('a file two earlier messages had comes back once', () => {
    const c = chat()
      .sends('1', 'the plums', [file('a')])
      .notSent('1', false)
    c.sendsIt('2').notSent('2')
    c.files = []
    c.sendsIt('3').inChat('3').allTakenBack('the plums', '1', '2')
    expect(names(c.files)).toEqual(['plan.txt'])
  })

  it('and once more with fewer words: the last one has them', () => {
    const more = () => {
      const c = chat().sends('1', 'the plums').notSent('1', false)
      c.text += ' and the pears'
      c.sendsIt('2').notSent('2')
      c.text = 'the plums'
      return c.sendsIt('3').inChat('3')
    }
    expect(more().arrives('1').last.arrivedAfterAll).toEqual([
      { id: '1', is: 'twice' },
    ])
    expect(more().takenBack('1', 'the plums').text).toBe('')
  })

  it('reworded, with the same file: the file comes back once', () => {
    const c = chat()
      .sends('1', 'read the plan', [file('a')])
      .notSent('1', false)
    c.text = 'read this plan'
    c.sendsIt('2').arrives('1', '2').allTakenBack('', '1', '2')
    expect(c.text).toBe('read the plan\n\nread this plan')
    expect(ids(c.files)).toEqual(['a'])
  })

  it('both arrive after the copy was deleted: said', () => {
    const c = chat().sends('1', 'the plums').notSent('1').sendsIt('2')
    c.notSent('2')
    c.text = ''
    expect(c.arrives('1').last.arrivedAfterAll).toEqual([])
    expect(c.arrives('2').last.arrivedAfterAll).toEqual([
      { id: '2', is: 'twice' },
    ])
  })

  it('many times: the next send does not wait for it', () => {
    const c = chat().sends('0', 'the plums and the pears. '.repeat(80))
    for (let i = 1; i <= 30; i += 1) c.notSent(`${i - 1}`).sendsIt(`${i}`)
    const start = performance.now()
    c.arrives('30').sends('next', 'the apples').arrives('0')
    expect(performance.now() - start).toBeLessThan(1_000)
    expect(c.last.arrivedAfterAll).toEqual([{ id: '0', is: 'twice' }])
  })

  it('three times, the middle one removed, the others taken back: once', () => {
    const c = chat().sends('1', 'the plums').notSent('1', false).sendsIt('2')
    c.notSent('2', false).arrives('2').sendsIt('3').arrives('1', '3')
    c.does({ kind: 'removed', id: '2' }).allTakenBack('the plums', '1', '3')
    expect(c.text).toBe('the plums')
  })

  it('the later one removed while its copy is in the composer: once', () => {
    const c = chat().sends('1', 'the plums').notSent('1', false).sendsIt('2')
    c.notSent('2', false).arrives('1', '2').does({ kind: 'removed', id: '2' })
    expect(c.text).toBe('the plums')
    c.sendsIt('3').arrives('3').allTakenBack('the plums', '1', '3')
    expect(c.text).toBe('the plums')
  })

  it('one of two equal ones, the other deleted: both come back', () => {
    const c = chat().sends('1', 'go').sends('2', 'go')
    c.notSent('1', false).notSent('2', false)
    c.text = 'go'
    c.sendsIt('3').arrives('1', '2', '3').allTakenBack('go', '1', '2', '3')
    expect(c.text).toBe('go\n\ngo')
  })

  it('past the composer, such as an answer: its copy stays its own', () => {
    const c = chat().sends('1', 'ok').notSent('1', false)
    c.does({
      kind: 'sent',
      message: { id: '2', text: 'Tree: ok', attachments: [] },
      fromComposer: false,
    })
    expect(c.arrives('1').last.arrivedAfterAll).toEqual([
      { id: '1', is: 'copy' },
    ])
  })

  it('a file alone, sent again', () => {
    const c = chat()
      .sends('1', '', [file('a')])
      .notSent('1')
      .sendsIt('2')
    expect(c.takenBack('1', '').files).toEqual([])
    expect(names(c.notSent('2').files)).toEqual(['plan.txt'])
  })

  it('a file alone has nothing to do with the next message', () => {
    const c = chat()
      .sends('1', '', [file('a')])
      .notSent('1', false)
    c.sends('2', 'something else')
    expect(names(c.takenBack('1', '').files)).toEqual(['plan.txt'])
  })
})

describe('taken back out of the queue', () => {
  it('comes back whole beside longer words that contain it', () => {
    const c = chat().sends('1', 'yes').notSent('1').sendsIt('2').arrives('2')
    c.text = 'yes, and also the docs'
    c.takenBack('2', 'yes')
    expect(c.text).toBe('yes\n\nyes, and also the docs')
  })

  it('cannot be reported as lost afterwards', () => {
    // Its call hangs, a Stop takes it out, the person sends it again.
    const c = chat().sends('1', 'the plums').takenBack('1', 'the plums')
    c.sendsIt('2').arrives('2')
    expect(c.notSent('1').text).toBe('')
    expect(c.state('1')).toBe('withdrawn')
  })

  it('comes back as it was written, not as the queue has it', () => {
    const c = chat()
      .sends('1', 'the plums', [file('a')])
      .arrives('1')
    c.takenBack('1', '<attached-file>…</attached-file> the plums')
    expect(c.text).toBe('the plums')
    expect(names(c.files)).toEqual(['plan.txt'])
  })

  it('without a record, as the queue has it: another device sent it', () => {
    expect(chat().takenBack('9', 'the pears').text).toBe('the pears')
  })

  it('a short message does not take its words out of a longer one', () => {
    const c = chat().sends('1', 'yes').sends('2', 'yes, and the docs')
    c.notSent('1', false).notSent('2', false)
    const before = c.text
    c.arrives('1', '2')
    c.does({
      kind: 'taken-back',
      messages: [
        { id: '1', text: 'yes', attachments: [], sure: true },
        { id: '2', text: 'yes, and the docs', attachments: [], sure: true },
      ],
    })
    expect(c.text).toBe(before)
    expect(ids(c.last.returned)).toEqual(['1', '2'])
  })

  it('two equal messages, one copy deleted: both are there', () => {
    const c = chat().sends('1', 'go').sends('2', 'go')
    c.notSent('1', false).notSent('2', false)
    expect(c.text).toBe('go\n\ngo')
    c.text = 'go'
    expect(c.allTakenBack('go', '1', '2').text).toBe('go\n\ngo')
  })

  it('two equal messages one by one, one copy deleted: both are there', () => {
    const c = chat().sends('1', 'go').sends('2', 'go')
    c.notSent('1', false).notSent('2', false)
    c.text = 'go'
    c.takenBack('1', 'go').takenBack('2', 'go')
    expect(c.text).toBe('go\n\ngo')
  })

  it('a copy deleted before the next send claims nothing any more', () => {
    const c = chat().sends('1', 'go').sends('3', 'go').notSent('1')
    c.sends('2', 'other').notSent('3', false).arrives('3')
    expect(c.text).toBe('go')
    expect(c.takenBack('3', 'go').text).toBe('go')
  })

  it('changed in the queue: comes back as it was changed', () => {
    const c = chat().sends('1', 'the plums').arrives('1')
    c.does({ kind: 'edited', id: '1', text: 'the red plums' })
    expect(c.takenBack('1', 'the red plums').text).toBe('the red plums')
  })

  it('nobody can tell: it comes back, and is asked about', () => {
    const c = chat().sends('1', 'one').arrives('1').takenBack('1', 'one', false)
    expect(c.text).toBe('one')
    expect(ids(messagesToAsk(c.records))).toEqual(['1'])
  })

  /** May have arrived, and did: its copy stands in the composer. */
  const late = () => {
    const c = chat()
      .sends('1', 'the plums', [file('a')])
      .notSent('1', false)
    return c.arrives('1')
  }

  it('its copy deleted: all of it comes back', () => {
    const c = late()
    c.text = ''
    c.files = []
    c.takenBack('1', 'the plums')
    expect(c.text).toBe('the plums')
    expect(names(c.files)).toEqual(['plan.txt'])
  })

  it('its copy still there, with more around it: said, not doubled', () => {
    const c = late()
    c.text = 'And the plums!'
    c.takenBack('1', 'the plums')
    expect(c.text).toBe('And the plums!')
    expect(c.files).toHaveLength(1)
    expect(ids(c.last.returned)).toEqual(['1'])
    expect(c.last.composer).toBeUndefined()
  })

  it('its file attached again by hand: not doubled', () => {
    const c = late()
    c.files = [file('by-hand')]
    expect(ids(c.takenBack('1', 'the plums').files)).toEqual(['by-hand'])
  })

  it('a file taken out of the copy is sent anew, or named when it is gone', () => {
    const stored = { ...file('a'), attachmentId: 'deleted-with-the-chip' }
    const c = chat()
      .sends('1', 'the plums', [
        stored,
        { ...stored, id: 'b', name: 'gone.txt', file: undefined },
      ])
      .notSent('1', false)
    c.files = []
    c.takenBack('1', 'the plums')
    expect(names(c.files)).toEqual(['plan.txt'])
    expect(c.files[0]).not.toHaveProperty('attachmentId')
    expect(c.last.returned[0].lostFiles).toEqual(['gone.txt'])
  })
})

it('keeps the last few that are settled, and all that are open', () => {
  const c = chat().sends('open', 'the first of all')
  for (let i = 0; i < SETTLED_KEPT + 5; i += 1) {
    c.sends(`${i}`, `message ${i}`).notSent(`${i}`)
  }
  // A reload could still lose them.
  expect(c.records).toHaveLength(SETTLED_KEPT + 6)
  c.draftSaved()
  expect(c.records).toHaveLength(SETTLED_KEPT + 1)
  expect(c.state('open')).toBe('out')
  expect(c.state('4')).toBeUndefined()
})

it('keeps what waits in the queue, however much is settled after it', () => {
  const c = chat()
    .sends('waits', 'the plums', [file('a')])
    .arrives('waits')
  for (let i = 0; i < SETTLED_KEPT + 5; i += 1) {
    c.sends(`${i}`, `message ${i}`).notSent(`${i}`)
  }
  c.files = []
  expect(names(c.takenBack('waits', 'the plums').files)).toEqual(['plan.txt'])
})

it.each([
  ['the plums', 'And the plums!', true],
  ['the plums', 'the plumsy ones', false],
  ['- a\n- b', 'first:\n- a\n- b', true],
  ['', 'anything', true],
  ['修复登录', '修复登录的问题', true],
  ['the plums', '', false],
])('%j stands in %j: %s', (words, text, there) => {
  expect(standsIn(words, text)).toBe(there)
})
