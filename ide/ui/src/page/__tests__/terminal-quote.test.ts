import type { Host } from '@iii-dev/console-ui'
import { beforeEach, describe, expect, it, vi } from 'vitest'

const copyText = vi.hoisted(() => vi.fn())
vi.mock('@iii-dev/console-ui/format', () => ({ copyText }))
import { addToChat, terminalQuote } from '../terminal-quote'

describe('marked terminal text', () => {
  it('goes into a code block that says where it is from', () => {
    expect(terminalQuote('dev', '\n$ make   \nerror: no rule  \n\n')).toBe(
      'From the terminal "dev":\n\n```\n$ make\nerror: no rule\n```\n',
    )
    expect(terminalQuote(' ', 'x')).toBe('From the terminal:\n\n```\nx\n```\n')
    // Indentation means something in a stack trace.
    expect(terminalQuote('dev', '\n  at main\n\tat run')).toContain('```\n  at main\n\tat run\n```')
  })

  it('is nothing when only blanks are marked', () => {
    for (const marked of ['', '  \n \t\n', '\x1b[0m']) expect(terminalQuote('dev', marked)).toBeNull()
  })

  it('carries no escape sequence and no control character', () => {
    const quote = terminalQuote('d\x07"ev', '\x1b[31mred\x1b[0m \x1b]8;;https://a.b\x07link\x1b]8;;\x1b\\ \x9bx\x00\r\nnext')
    expect(quote).toBe('From the terminal "d\'ev":\n\n```\nred link x\nnext\n```\n')
  })

  it('stays one block whatever is in it', () => {
    const quote = terminalQuote('dev', 'cat README\n````md\n```js\n````') ?? ''
    expect(quote.split('\n').filter((line) => line === '`````')).toHaveLength(2)
  })

  it('is cut where it gets long, and says by how much', () => {
    const many = terminalQuote('dev', Array.from({ length: 1_600 }, (_, n) => `line ${n + 1}`).join('\n')) ?? ''
    expect(many).toContain('\nline 400\n… 1,200 more lines\n```')
    expect(many).not.toContain('line 401')
    const wide = terminalQuote('dev', Array.from({ length: 4 }, () => 'x'.repeat(12_000)).join('\n')) ?? ''
    expect(wide).toContain('\n… 2 more lines\n')
    expect(wide.length).toBeLessThan(30_200)
    const endless = terminalQuote('dev', 'y'.repeat(90_000)) ?? ''
    expect(endless).toContain('y…\n```')
    expect(endless.length).toBeLessThan(30_200)
  })
})

describe('adding it to a chat', () => {
  beforeEach(() => copyText.mockReset().mockResolvedValue(true))
  const host = (compose?: (request: object) => unknown) => ({ chat: compose ? { compose } : {} }) as unknown as Host

  it("goes to the terminal's own chat, and is never sent", async () => {
    const compose = vi.fn((_request: object) => 'composed')
    expect(await addToChat(host(compose), 'chat-a', 'text')).toBe('composed')
    expect(compose).toHaveBeenCalledExactlyOnceWith({ text: 'text', sessionId: 'chat-a' })
    expect(copyText).not.toHaveBeenCalled()
  })

  it('is copied where that chat is not open, or no chat can be told apart', async () => {
    expect(await addToChat(host(() => 'unavailable'), 'chat-a', 'text')).toBe('copied')
    expect(await addToChat(host(() => 'ambiguous'), null, 'text')).toBe('copied')
    expect(await addToChat(host(), 'chat-a', 'text')).toBe('copied')
    expect(copyText).toHaveBeenCalledTimes(3)
    copyText.mockResolvedValue(false)
    expect(await addToChat(host(), 'chat-a', 'text')).toBe('lost')
  })
})
