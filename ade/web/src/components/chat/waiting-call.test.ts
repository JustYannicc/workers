// @vitest-environment jsdom
import { describe, expect, it } from 'vitest'
import { waitingCallFor } from './waiting-call'

const buttons = (id: string) =>
  `<div data-message-id="${id}"><p tabindex="0" id="in-${id}"></p><div data-approval-actions id="${id}"></div></div>`
const link = (id: string) =>
  `<div data-message-id="${id}"><div data-answer-at id="${id}"><a href="https://desk.example.com" id="in-${id}"></a></div></div>`
const row = (id: string, ...cards: string[]) =>
  `<div data-message-row="${id}" id="${id}">${cards.join('')}</div>`

function answers(html: string, focused?: string) {
  const view = document.createElement('div')
  view.className = 'chat-message-stack'
  view.innerHTML = html
  const at = focused ? view.querySelector(`#${focused}`) : null
  return waitingCallFor(view, at)?.id
}

describe('waitingCallFor', () => {
  it('takes the only waiting call when nothing is focused', () => {
    expect(answers(row('r', buttons('a')))).toBe('a')
    expect(answers(row('r', buttons('a')) + row('s'), 's')).toBe('a')
    expect(answers(row('r'))).toBeUndefined()
  })

  it('takes the focused call among several, in one row too', () => {
    const batch = row('r', buttons('a'), buttons('b'))
    expect(answers(batch, 'in-b')).toBe('b')
    expect(answers(batch, 'r')).toBeUndefined()
    expect(answers(batch)).toBeUndefined()
    const rows = row('r', buttons('a')) + row('s', buttons('b'))
    expect(answers(rows, 's')).toBe('b')
  })

  it('takes the only waiting call of the batch around the focused one', () => {
    const done = row(
      'done',
      '<div data-message-id="d" tabindex="0" id="d"></div>',
    )
    const batch = row('r', done, row('ra', buttons('a')))
    expect(answers(batch + row('s', buttons('b')), 'd')).toBe('a')
    const both = row('r', done, row('ra', buttons('a')), row('rb', link('b')))
    expect(answers(both, 'd')).toBeUndefined()
  })

  it('never goes past a call that is answered elsewhere to another one', () => {
    for (const html of [
      row('r', link('a'), buttons('b')),
      row('r', link('a')) + row('s', buttons('b')),
    ]) {
      expect(answers(html, 'in-a')).toBe('a')
      expect(answers(html)).toBeUndefined()
    }
  })

  it('leaves out a focus in another chat', () => {
    const [view, other] = [0, 1].map(() => document.createElement('div'))
    view.innerHTML = row('r', buttons('a')) + row('s', buttons('b'))
    other.innerHTML = row('t', buttons('c'))
    expect(waitingCallFor(view, other.querySelector('#in-c'))).toBeNull()
  })
})
