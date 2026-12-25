// Run: node --test src/lib/snapshots.test.ts (Node >= 23.6 strips types).
import assert from 'node:assert/strict'
import { afterEach, beforeEach, describe, it, mock } from 'node:test'
import type { Host } from '@iii-dev/console-ui'
import {
  claimSnapshot,
  ON_SNAPSHOT_FUNCTION_ID,
  registerSnapshots,
  SNAPSHOTS_CLAIM_FUNCTION_ID,
  SNAPSHOTS_DONE_FUNCTION_ID,
  SNAPSHOTS_READ_FUNCTION_ID,
  SNAPSHOTS_WAITING_FUNCTION_ID,
  snapshotName,
} from './snapshots.ts'

const PICTURE = Uint8Array.from({ length: 10 }, (_, i) => 250 - i)

/** A worker that hands out four bytes at a time. */
interface Behaviour {
  waiting?: string[]
  mine?: boolean
  text?: string | null
  broken?: boolean
  deaf?: boolean
}
function fakeWorker(options: Behaviour = {}) {
  const calls: Array<{ fn: string; input: Record<string, unknown> }> = []
  const call = async (fn: string, input: Record<string, unknown> = {}) => {
    calls.push({ fn, input })
    if (fn === SNAPSHOTS_WAITING_FUNCTION_ID) return { ids: options.waiting ?? [] }
    if (fn === SNAPSHOTS_CLAIM_FUNCTION_ID) {
      if (options.mine === false) return { snapshot: null }
      return {
        snapshot: { app: 'Notes', title: 'Shopping', mime: 'image/png', size: 10, text: options.text ?? null },
      }
    }
    if (fn === SNAPSHOTS_READ_FUNCTION_ID) {
      const at = input.offset as number
      return { data: options.broken ? '' : Buffer.from(PICTURE.slice(at, at + 4)).toString('base64') }
    }
    if (options.deaf) throw new Error('no answer')
    options.waiting = options.waiting?.filter((id) => id !== input.id)
    return { forgotten: true }
  }
  return { options, calls, names: () => calls.map((c) => c.fn), call: call as Host['iii']['call'] }
}

describe('a SnapShot’s name', () => {
  it('says the app and the window, fit for a file', () => {
    assert.equal(snapshotName({ app: 'Notes', title: 'Shopping' }), 'Notes – Shopping')
    assert.equal(snapshotName({ app: 'Code', title: 'src/lib: a\n<b>' }), 'Code – src lib a b')
    assert.equal(snapshotName({ app: 'Notes', title: 'Notes' }), 'Notes')
    assert.equal(snapshotName({ app: '', title: ' ' }), 'SnapShot')
    assert.equal(Array.from(snapshotName({ app: '🌱'.repeat(100), title: '' })).length, 80)
  })
})

describe('claiming one', () => {
  it('reads the picture to its end and adds the text', async () => {
    const worker = fakeWorker({ text: 'Bread' })
    const files = await claimSnapshot(worker, 's1', 12.6)
    assert.deepEqual(
      files?.map((f) => [f.name, f.type]),
      [
        ['Notes – Shopping.png', 'image/png'],
        ['Notes – Shopping.txt', 'text/plain'],
      ],
    )
    assert.deepEqual(new Uint8Array(await (files as File[])[0].arrayBuffer()), PICTURE)
    assert.equal(await (files as File[])[1].text(), 'Bread')
    assert.deepEqual(worker.calls[0].input, { id: 's1', used_ms_ago: 13 })
    assert.deepEqual(
      worker.calls.slice(1).map((c) => c.input.offset),
      [0, 4, 8],
    )
  })

  it('leaves it to the page that got it, and gives up on a broken one', async () => {
    assert.equal(await claimSnapshot(fakeWorker({ mine: false }), 's1', undefined), null)
    await assert.rejects(claimSnapshot(fakeWorker({ broken: true }), 's1', undefined))
  })
})

describe('a console page', () => {
  const saved = { window: globalThis.window, document: globalThis.document, sessionStorage: globalThis.sessionStorage }
  let page: EventTarget & { location: { hash: string } }
  let stored: Map<string, string>
  beforeEach(() => {
    page = Object.assign(new EventTarget(), { location: { hash: '#/chat' } })
    stored = new Map()
    const sessionStorage = {
      getItem: (key: string) => stored.get(key) ?? null,
      setItem: (key: string, value: string) => void stored.set(key, value),
    }
    Object.assign(globalThis, { window: page, document: { hasFocus: () => false } })
    Object.defineProperty(globalThis, 'sessionStorage', { value: sessionStorage, configurable: true, writable: true })
    mock.timers.enable({ apis: ['setTimeout'] })
  })
  afterEach(() => {
    mock.timers.reset()
    Object.assign(globalThis, saved)
  })

  /** What is under way ends; the clock stands still but for `ms`. */
  const settled = async (ms = 0) => {
    if (ms > 0) mock.timers.tick(ms)
    for (let i = 0; i < 30; i++) await new Promise((resolve) => setImmediate(resolve))
  }
  function open(worker: ReturnType<typeof fakeWorker>, answer: 'composed' | 'unavailable' = 'composed') {
    const drafts: File[][] = []
    let hear: (event: unknown) => void = () => {}
    let connection: (state: unknown) => void = () => {}
    let observed: unknown
    const host = {
      iii: {
        browserId: 'b1',
        call: worker.call,
        on: (_: string, handler: typeof hear) => {
          hear = handler
          return () => {
            hear = () => {}
          }
        },
        observe: (source: unknown, target: string) => {
          observed = [source, target]
          return () => {}
        },
        addConnectionStateListener: (listener: (state: unknown) => void) => {
          connection = listener
          listener('connected')
          return () => {}
        },
      },
      chat: {
        compose: (draft: { files?: File[]; submit?: boolean }) => {
          assert.equal(draft.submit, undefined, 'never sent')
          drafts.push(draft.files ?? [])
          return answer
        },
      },
    } as unknown as Host
    const end = registerSnapshots(host)
    return {
      drafts,
      end,
      hear: (event: unknown) => hear(event),
      reconnect: () => connection('connected'),
      observed: () => observed,
    }
  }

  it('puts a new one into the draft and says so', async () => {
    const worker = fakeWorker()
    const { drafts, hear, observed } = open(worker)
    await settled()
    assert.deepEqual(observed(), [{ function_id: ON_SNAPSHOT_FUNCTION_ID }, 'iii::computer-ui::snapshot::b1'])
    hear({ id: 's1' })
    hear({ id: 's1' })
    await settled()
    assert.deepEqual(
      drafts.map((files) => files.length),
      [1],
    )
    assert.equal(worker.calls.at(-1)?.fn, SNAPSHOTS_DONE_FUNCTION_ID)
    assert.deepEqual(worker.calls.find((c) => c.fn === SNAPSHOTS_CLAIM_FUNCTION_ID)?.input, { id: 's1' })
  })

  it('takes those that waited, once its chat is on screen', async () => {
    const { drafts } = open(fakeWorker({ waiting: ['s1', 's2'] }))
    await settled()
    assert.equal(drafts.length, 0)
    await settled(1_500)
    assert.equal(drafts.length, 2)
  })

  it('asks again for one whose page vanished', async () => {
    const worker = fakeWorker({ mine: false })
    const { drafts, hear } = open(worker)
    hear({ id: 's1' })
    await settled(1_500)
    Object.assign(worker.options, { mine: true, waiting: ['s1'] })
    await settled(59_000)
    assert.equal(drafts.length, 0)
    await settled(500)
    assert.equal(drafts.length, 1)
  })

  it('puts it there once, also when the worker does not hear so', async () => {
    const worker = fakeWorker({ waiting: ['s1'], deaf: true })
    const { drafts } = open(worker)
    await settled(1_500)
    await settled(61_000)
    assert.equal(drafts.length, 1)
    worker.options.deaf = false
    await settled(61_000)
    assert.equal(drafts.length, 1)
    assert.deepEqual(worker.options.waiting, [])
  })

  it('still says so after a reconnect, when the worker lists it no more', async () => {
    const worker = fakeWorker({ waiting: ['s1'], deaf: true })
    const { drafts, reconnect } = open(worker)
    await settled(1_500)
    worker.options.waiting = []
    worker.options.deaf = false
    worker.calls.length = 0
    reconnect()
    await settled(1_500)
    assert.ok(worker.names().includes(SNAPSHOTS_DONE_FUNCTION_ID))
    assert.equal(drafts.length, 1)
  })

  it('asks a second time after it opened, for one that a page before it held', async () => {
    const worker = fakeWorker()
    const { drafts } = open(worker)
    await settled(1_500)
    worker.options.waiting = ['s1']
    await settled(59_500)
    assert.equal(drafts.length, 1)
  })

  it('leaves them alone in a browser that a program drives', async () => {
    Object.defineProperty(globalThis.navigator, 'webdriver', { value: true, configurable: true })
    const worker = fakeWorker({ waiting: ['s1'] })
    open(worker).hear({ id: 's1' })
    await settled(1_500)
    Reflect.deleteProperty(globalThis.navigator, 'webdriver')
    assert.deepEqual(worker.names(), [])
  })

  it('says how long ago it was used, also after a reload', async () => {
    const worker = fakeWorker()
    stored.set('computer-ui:snapshots:used-at', String(Date.now() - 5_000))
    open(worker).hear({ id: 's0' })
    await settled()
    const before = worker.calls.find((c) => c.fn === SNAPSHOTS_CLAIM_FUNCTION_ID)?.input.used_ms_ago as number
    assert.ok(before >= 5_000 && before < 6_000, `${before}`)
    worker.calls.length = 0
    const { hear } = open(worker)
    page.dispatchEvent(new Event('pointerdown'))
    hear({ id: 's1' })
    await settled()
    const ago = worker.calls.find((c) => c.fn === SNAPSHOTS_CLAIM_FUNCTION_ID)?.input.used_ms_ago as number
    assert.ok(ago >= 0 && ago < 1000, `${ago}`)
  })

  it('keeps one waiting that no draft took', async () => {
    const worker = fakeWorker()
    open(worker, 'unavailable').hear({ id: 's1' })
    await settled()
    assert.ok(!worker.names().includes(SNAPSHOTS_DONE_FUNCTION_ID))
  })

  it('asks for none where no chat can show it, nor once it ended', async () => {
    for (const hash of ['#/worker/computer', '#/traces']) {
      page.location.hash = hash
      const alone = fakeWorker({ waiting: ['s1'] })
      const { hear } = open(alone)
      // Its settings, over it.
      page.location.hash = '#/configuration/computer'
      hear({ id: 's1' })
      await settled(1_500)
      assert.deepEqual(alone.names(), [])
    }
    page.location.hash = '#/chat'
    const worker = fakeWorker()
    const { end, hear } = open(worker)
    end()
    hear({ id: 's1' })
    page.dispatchEvent(new Event('focus'))
    await settled(61_000)
    assert.deepEqual(worker.names(), [])
  })
})
