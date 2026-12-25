import { describe, expect, it } from 'vitest'
import { approvalNote, approvalText } from './approval-note'

describe('approvalText', () => {
  it.each([
    ['browser:0a1b2c3d', 'Allowed in the browser'],
    ['iii-cli:call', 'Allowed from a terminal'],
    ['telegram-bot', 'Allowed on Telegram'],
    ['harness-tui-1f', 'Allowed in the terminal client'],
    ['slack', 'Allowed on Slack'],
    ['slackish', 'Allowed through \u2068slackish\u2069'],
    [undefined, 'Allowed'],
  ])('names the way %s came in, never a person', (by, text) => {
    expect(approvalText({ decision: 'allow', by })).toBe(text)
  })

  it('says a denial', () => {
    expect(approvalText({ decision: 'deny', by: 'iii-cli:call' })).toBe(
      'Denied from a terminal',
    )
  })
})

describe('approvalNote', () => {
  it('reads the note and ignores anything else', () => {
    const approval = { decision: 'allow', by: 'iii-cli:call' }
    expect(approvalNote({ turn_id: 't', approval })).toEqual(approval)
    expect(approvalNote({ approval: { decision: 'deny', by: 7 } })).toEqual({
      decision: 'deny',
    })
    for (const approval of [undefined, 'allow', {}, { decision: 'maybe' }]) {
      expect(approvalNote({ approval })).toBeUndefined()
    }
    expect(approvalNote(undefined)).toBeUndefined()
  })
})
