/** Whose clicks and keys count in the video view: the host in the worker's
 * Chromium decides, the page takes the tab before its first click. */
import { describe, expect, it } from 'vitest'
import hostSource from '../../../live-view/host.js?raw'
import { LiveStream } from './live-stream'

type Sent = { method: string; params: Record<string, unknown> }

/** `live-view/host.js` in a Chromium that only writes down what it is sent. */
function host() {
  const sent: Sent[] = []
  const listener = { addListener: () => {} }
  const chrome = {
    debugger: {
      onEvent: listener,
      onDetach: listener,
      sendCommand: async (_: unknown, method: string, params: Record<string, unknown>) => {
        sent.push({ method, params })
      },
    },
  }
  // A plain script: its names are its own, and what it calls global is ours.
  const load = new Function(
    'globalThis',
    'chrome',
    'navigator',
    `${hostSource}\nreturn { streams, inputPump, control: controlTab }`,
  )
  const { streams, inputPump, control } = load({}, chrome, { platform: 'Linux' }) as {
    streams: Map<string, Record<string, unknown>>
    inputPump: (stream: object) => (message: object) => void
    control: (args: object) => number
  }
  const viewer = (id: string, asks: boolean) => {
    const told: Record<string, unknown>[] = []
    const stream = {
      id,
      tabId: 1,
      targetId: 'T',
      inputAllowed: true,
      asks,
      pressed: { keys: new Map(), buttons: new Set(), point: { x: 0, y: 0 } },
      viewport: { width: 100, height: 100 },
      density: 1,
      control: { readyState: 'open', send: (data: string) => told.push(JSON.parse(data)) },
    }
    streams.set(id, stream)
    return { does: inputPump(stream), told }
  }
  return { sent, control, viewer }
}

const press = (down: boolean) => ({ t: down ? 'd' : 'u', x: 5, y: 6, button: 0, b: down ? 1 : 0, c: 1, m: 0 })
const key = (type: 'down' | 'up') => ({ t: 'k', type, key: 'a', code: 'KeyA', kc: 65, m: 0 })

describe('the live-view host', () => {
  it('takes clicks and keys only of whoever has the tab', () => {
    const { sent, control, viewer } = host()
    const mine = viewer('mine', true)
    const older = viewer('older', false)
    mine.does(press(true))
    expect(sent).toEqual([])
    older.does(key('down'))
    older.does(key('up'))
    expect(sent.splice(0)).toHaveLength(2)
    mine.does({ t: 'w', x: 1, y: 1, dx: 0, dy: 10 })
    expect(sent.splice(0)).toHaveLength(1)

    control({ target_id: 'T', held: true, stream_ids: ['mine'] })
    expect(mine.told.at(-1)).toMatchObject({ t: 'size', drives: true })
    expect(older.told.at(-1)).toMatchObject({ t: 'size', drives: false })
    older.does(press(true))
    older.does({ t: 'w', x: 1, y: 1, dx: 0, dy: 10 })
    expect(sent).toEqual([])
    mine.does(press(true))
    expect(sent.splice(0)).toMatchObject([{ params: { type: 'mousePressed' } }])
  })

  it('lets go of what is still held when the tab goes back', () => {
    const { sent, control, viewer } = host()
    const mine = viewer('mine', true)
    control({ target_id: 'T', held: true, stream_ids: ['mine'] })
    mine.does(press(true))
    mine.does(key('down'))
    sent.length = 0
    control({ target_id: 'T', held: true, stream_ids: [] })
    expect(sent).toMatchObject([
      { params: { type: 'mouseReleased', button: 'left', x: 5, y: 6 } },
      { params: { type: 'keyUp', code: 'KeyA' } },
    ])
    control({ target_id: 'T', held: false, stream_ids: [] })
    expect(sent).toHaveLength(2)
  })
})

describe('a click on the video', () => {
  const live = (takeControl: () => Promise<boolean>) => {
    const sent: { t: string }[] = []
    const stream = new LiveStream({
      iii: {} as never,
      sessionId: 'b1',
      viewerId: 'v',
      scale: () => 1,
      onStatus: () => {},
      takeControl,
    })
    const inner = stream as unknown as {
      input: boolean
      control: object
      drives: boolean
    }
    inner.input = true
    inner.control = { readyState: 'open', send: (data: string) => sent.push(JSON.parse(data)) }
    inner.drives = false
    return { stream, sent }
  }

  it('takes the tab first, and then arrives with everything after it', async () => {
    let taken = (_: boolean) => {}
    const { stream, sent } = live(() => new Promise((resolve) => (taken = resolve)))
    stream.press(true, 1, 1, 0, 1, 1, 0)
    stream.press(false, 1, 1, 0, 0, 1, 0)
    stream.text('hi')
    expect(sent).toEqual([])
    taken(true)
    await Promise.resolve()
    await Promise.resolve()
    expect(sent.map((m) => m.t)).toEqual(['d', 'u', 'i'])
  })

  it('does nothing when the tab stays with somebody else', async () => {
    let asked = 0
    const { stream, sent } = live(async () => {
      asked++
      return false
    })
    stream.press(true, 1, 1, 0, 1, 1, 0)
    await new Promise((resolve) => setTimeout(resolve, 0))
    stream.press(false, 1, 1, 0, 0, 1, 0)
    expect(sent).toEqual([])
    expect(asked).toBe(1)
  })
})
