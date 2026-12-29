// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { ChatFrameRegistration } from '@/types/injectable-ui'
import {
  chatFrameCommands,
  chooseChatFrame,
  chosenChatFrame,
  OWN_FRAME,
  OWN_FRAMES,
  offerChatFrame,
  offeredChatFrames,
  panelBelowRoom,
  readChatFrame,
  watchChatFrame,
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

  it('is read once and from its own plain fields', () => {
    let asked = 0
    const sly = {
      title: 'Mine',
      get id() {
        asked += 1
        return asked > 1 ? 'other' : 'mine'
      },
    }
    const offer = (frame: object) => () =>
      readChatFrame(frame as ChatFrameRegistration, 'worker', 'worker/page.js')
    expect(offer(sly)).toThrow('plain value')
    expect(asked).toBe(0)
    expect(offer(Object.create({ id: 'mine', title: 'Mine' }))).toThrow('id')
    const hidden = { id: 'mine', title: 'Mine' }
    Object.defineProperty(hidden, 'css', { value: 'x', enumerable: false })
    expect(offer(hidden)).toThrow('css is no field')
    expect(offer({ id: 'mine', title: 'Mine', [Symbol('s')]: 1 })).toThrow(
      'no field',
    )
  })

  it('never takes the place of one of ours', () => {
    const { key } = readChatFrame(
      { id: 'below', title: 'Below' },
      'ade',
      'ade/page.js',
    )
    expect(OWN_FRAMES.map((frame) => frame.key)).not.toContain(key)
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
  afterEach(() => localStorage.clear())

  it('follows another tab, also after a choice this one could not keep', () => {
    const off = vi.spyOn(Storage.prototype, 'setItem')
    off.mockImplementation(() => {
      throw new Error('full')
    })
    chooseChatFrame(OWN_FRAMES[1].key)
    expect(chosenChatFrame()).toBe(OWN_FRAMES[1].key)
    off.mockRestore()
    const heard = vi.fn()
    const stop = watchChatFrame(heard)
    localStorage.setItem('iii-chat-frame', OWN_FRAMES[2].key)
    window.dispatchEvent(new StorageEvent('storage', { key: 'iii-chat-frame' }))
    expect(heard).toHaveBeenCalled()
    expect(chosenChatFrame()).toBe(OWN_FRAMES[2].key)
    stop()
  })

  it("goes to every frame and back to the ADE's own from the palette", () => {
    const off = offerChatFrame(read({ panel: 'over' }))
    const rows = () =>
      chatFrameCommands(offeredChatFrames()).filter((row) => row.enabled?.())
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
    expect(offeredChatFrames()).toEqual(OWN_FRAMES)
    // The choice stays for when the worker is back.
    expect(chosenChatFrame()).toBe('worker/mine')
  })
})
