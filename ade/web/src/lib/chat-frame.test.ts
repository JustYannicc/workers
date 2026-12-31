// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest'
import type { LookOffer } from '@/types/injectable-ui'
import {
  chatFrameCommands,
  chatFrames,
  OWN_FRAME,
  OWN_FRAMES,
  panelBelowRoom,
  readChatFrame,
} from './chat-frame'

const offer = (from: object) =>
  readChatFrame(from as LookOffer<'chat-layout'>, 'worker', 'worker/page.js')
const read = (look: object = {}, more: object = {}) =>
  offer({ id: 'mine', title: 'Mine', look, ...more })

describe('a frame a worker offers', () => {
  it('is read into values of our own', () => {
    expect(read({ panel: 'below', conversation: 'full' })).toEqual({
      key: 'worker/mine',
      title: 'Mine',
      description: undefined,
      path: 'worker/page.js',
      revision: 'below full',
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
  ])('is refused with %s', (_, look, why) => {
    expect(() => read(look)).toThrow(why)
  })

  it.each([
    ['a wrong id', { id: 'Not Kebab' }, 'kebab-case'],
    ['an id too long to keep', { id: 'x'.repeat(200) }, "can't be kept"],
    ['no title', { title: ' ' }, 'title'],
    ['no look', { look: undefined }, 'a look is required'],
    ['code', { load: () => undefined }, 'load is no field'],
    ['its look beside it', { panel: 'below' }, 'panel is no field'],
  ])('is refused with %s', (_, more, why) => {
    expect(() => read({}, more)).toThrow(why)
  })

  it('is read once and from its own plain fields', () => {
    let asked = 0
    const sly = {
      get panel() {
        asked += 1
        return asked > 1 ? 'top' : 'below'
      },
    }
    expect(() => read(sly)).toThrow('plain value')
    expect(asked).toBe(0)
    const look = {}
    expect(() =>
      offer(Object.create({ id: 'mine', title: 'Mine', look })),
    ).toThrow('id')
    expect(read(Object.create({ panel: 'below' })).panel).toBe('beside')
    const hidden = Object.defineProperty({}, 'css', {
      value: 'x',
      enumerable: false,
    })
    expect(() => read(hidden)).toThrow('css is no field')
    expect(() => read({ [Symbol('s')]: 1 })).toThrow('no field')
  })

  it('never takes the place of one of ours', () => {
    const { key } = readChatFrame(
      { id: 'below', title: 'Below', look: {} },
      'ade',
      'ade/page.js',
    )
    expect(OWN_FRAMES.map((frame) => frame.key)).not.toContain(key)
  })

  it('has one short line of words with nothing hidden in it', () => {
    const { title, description } = read(
      {},
      {
        title: `A\n\u202E${'x'.repeat(90)}`,
        description: 'y'.repeat(300),
      },
    )
    expect(title.startsWith('A U+202E')).toBe(true)
    expect([...title]).toHaveLength(60)
    expect([...(description ?? '')]).toHaveLength(120)
  })
})

describe('a panel below the conversation', () => {
  it('leaves the conversation its height and ten lines, with large text and a tall box too', () => {
    for (const height of [320, 420, 600, 800, 1200, 2000])
      for (const taken of [120, 200, 420])
        for (const em of [14, 16, 24, 32]) {
          const room = panelBelowRoom({ height, taken, em })
          if (room === null) continue
          // Also when a side chat takes the most there is.
          const left = height - taken - room.most
          expect(left).toBeGreaterThanOrEqual(Math.floor(height * 0.4))
          expect(left).toBeGreaterThanOrEqual(10 * 1.7 * em)
          expect(room.height).toBeLessThanOrEqual(room.most)
          expect(room.height).toBeGreaterThanOrEqual(160)
          expect(room.height).toBeLessThanOrEqual(320)
        }
  })

  it('is there on a usual screen, and gives way on a small one', () => {
    const height = (room: [number, number, number]) =>
      panelBelowRoom({ height: room[0], taken: room[1], em: room[2] })?.height
    expect(height([800, 200, 16])).toBe(280)
    expect(height([420, 160, 16])).toBeUndefined()
    // Large text: ten of its lines come first.
    expect(height([700, 200, 20])).toBe(160)
    expect(height([700, 200, 32])).toBeUndefined()
  })

  it('comes back only with some room to spare, so that the two never take turns', () => {
    const room = { height: 800, taken: 310, em: 16 }
    expect(panelBelowRoom(room, true)).not.toBeNull()
    expect(panelBelowRoom(room, false)).toBeNull()
    expect(panelBelowRoom({ ...room, taken: 270 }, false)).not.toBeNull()
  })
})

describe('the choice', () => {
  const offs: (() => void)[] = []
  afterEach(() => {
    chatFrames.choose(OWN_FRAME.key)
    for (const off of offs.splice(0)) off()
    localStorage.clear()
  })

  const rows = () => chatFrameCommands().filter((row) => row.enabled?.())

  it("goes to every frame and back to the ADE's own from the palette", () => {
    offs.push(chatFrames.offer(read({ panel: 'over' })))
    expect(chatFrameCommands().map(({ title }) => title)).toEqual([
      "Chat layout: The ADE's own",
      'Chat layout: Panel below',
      'Chat layout: Only the conversation',
      'Chat layout: Mine',
    ])
    expect(rows().map((row) => row.title)).not.toContain(
      `Chat layout: ${OWN_FRAME.title}`,
    )
    rows()
      .find((row) => row.title === 'Chat layout: Mine')
      ?.run()
    expect(chatFrames.view().wanted).toBe('worker/mine')
    rows()[0].run()
    expect(chatFrames.view().wanted).toBe(OWN_FRAME.key)
  })

  it('stays for when the worker is back', () => {
    const off = chatFrames.offer(read({ panel: 'over' }))
    chatFrames.choose('worker/mine')
    off()
    expect(chatFrames.view().offers).toEqual(OWN_FRAMES)
    expect(chatFrames.view().wanted).toBe('worker/mine')
  })

  it('takes one of ours from another device at once, and asks for a worker’s', () => {
    chatFrames.receive('ade:below')
    expect(chatFrames.view().wanted).toBe('ade:below')
    offs.push(chatFrames.offer(read({ panel: 'over' })))
    chatFrames.receive('worker/mine')
    const { wanted, question } = chatFrames.view()
    expect([wanted, question?.key]).toEqual([OWN_FRAME.key, 'worker/mine'])
  })
})
