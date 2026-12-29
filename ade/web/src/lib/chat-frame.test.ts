// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest'
import type { ChatFrameRegistration } from '@/types/injectable-ui'
import {
  chatFrameCommands,
  chooseChatFrame,
  chosenChatFrame,
  OWN_FRAME,
  OWN_FRAMES,
  offerChatFrame,
  panelBelowHeight,
  readChatFrame,
} from './chat-frame'

const read = (more: object = {}) =>
  readChatFrame(
    { id: 'mine', title: 'Mine', ...more } as ChatFrameRegistration,
    'worker',
    'worker/page.js',
  )

describe('a frame a worker offers', () => {
  it('is read into values of our own', () => {
    expect(read({ panel: 'below', conversation: 'full' })).toEqual({
      key: 'worker/mine',
      title: 'Mine',
      description: undefined,
      path: 'worker/page.js',
      panel: 'below',
      conversation: 'full',
    })
    // Nothing said: as the chat stands, and as wide as the person set it.
    expect(read()).toMatchObject({ panel: 'beside', conversation: undefined })
  })

  it.each([
    ['a field that is none', { header: false }, 'header is no field'],
    ['a style', { style: 'position:fixed' }, 'style is no field'],
    ['a panel that is none', { panel: 'top' }, 'panel is one of'],
    ['a width as text', { conversation: '100vw' }, 'conversation is one of'],
    ['a size', { panelSize: 300 }, 'panelSize is no field'],
    ['another order', { areas: ['box', 'header'] }, 'areas is no field'],
    ['a wrong id', { id: 'Not Kebab' }, 'kebab-case'],
    ['no title', { title: ' ' }, 'title'],
  ])('is refused with %s', (_, wrong, why) => {
    expect(() => read(wrong)).toThrow(why)
  })

  it('has one short line of words with nothing hidden in it', () => {
    const { title, description } = read({
      title: `A\n\u202E${'x'.repeat(90)}`,
      description: 'y'.repeat(300),
    })
    expect(title.startsWith('A U+202E')).toBe(true)
    expect([...title]).toHaveLength(60)
    expect([...(description ?? '')]).toHaveLength(120)
  })
})

describe('a panel below the conversation', () => {
  it('leaves the conversation its height, with large text and a tall box too', () => {
    for (const height of [320, 420, 600, 800, 1200, 2000])
      for (const taken of [120, 200, 420])
        for (const em of [14, 16, 24, 32]) {
          const panel = panelBelowHeight({ height, taken, em })
          if (panel === null) continue
          const left = height - taken - panel
          expect(left).toBeGreaterThanOrEqual(Math.floor(height * 0.4))
          expect(left).toBeGreaterThanOrEqual(10 * em)
          expect(panel).toBeGreaterThanOrEqual(160)
          expect(panel).toBeLessThanOrEqual(320)
        }
  })

  it('is there on a usual screen, and gives way on a small one', () => {
    expect(panelBelowHeight({ height: 800, taken: 200, em: 16 })).toBe(280)
    expect(panelBelowHeight({ height: 420, taken: 160, em: 16 })).toBeNull()
    // Large text: ten of its lines come first, the panel gets what is left.
    expect(panelBelowHeight({ height: 700, taken: 200, em: 32 })).toBe(180)
    expect(panelBelowHeight({ height: 700, taken: 240, em: 32 })).toBeNull()
  })
})

describe('the choice', () => {
  afterEach(() => localStorage.clear())

  it("goes to every frame and back to the ADE's own from the palette", () => {
    const off = offerChatFrame(read({ panel: 'over' }))
    const rows = () =>
      chatFrameCommands([...OWN_FRAMES, read()]).filter((row) =>
        row.enabled?.(),
      )
    expect(rows().map((row) => row.title)).not.toContain(
      `Chat layout: ${OWN_FRAME.title}`,
    )
    rows()
      .find((row) => row.title === 'Chat layout: Mine')
      ?.run()
    expect(chosenChatFrame()).toBe('worker/mine')
    expect(rows()[0].title).toBe(`Chat layout: ${OWN_FRAME.title}`)
    rows()[0].run()
    expect(chosenChatFrame()).toBe(OWN_FRAME.key)
    chooseChatFrame('worker/mine')
    off()
    // The choice stays for when the worker is back.
    expect(chosenChatFrame()).toBe('worker/mine')
  })
})
