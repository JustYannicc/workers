// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { getIiiClient } from '@/lib/iii-client'
import {
  fetchTranscriptTail,
  getSession,
  listSessions,
  setSessionDraft,
} from '@/lib/sessions/api'
import type { SessionMeta } from '@/lib/sessions/types'
import type { Attachment } from '@/types/chat'
import { type ConversationsApi, useConversations } from './use-conversations'

vi.mock('@/lib/iii-client', () => ({ getIiiClient: vi.fn() }))
vi.mock('@/lib/sessions/api', async (original) => ({
  ...(await original<typeof import('@/lib/sessions/api')>()),
  listSessions: vi.fn(),
  getSession: vi.fn(),
  setSessionDraft: vi.fn(),
  fetchTranscriptTail: vi.fn(),
}))
type News = Record<string, (event: unknown) => void>
/** Every browser that is open hears the news. */
const heard = new Set<News>()
const news = (what: string, event: unknown) => {
  for (const one of [...heard]) one[what]?.(event)
}
vi.mock('@/lib/sessions/events', () => ({
  subscribeSessionDirectory: (_c: unknown, h: News) => {
    heard.add(h)
    return () => void heard.delete(h)
  },
  subscribeSessionTranscript: () => () => {},
}))

let api: ConversationsApi
let root: Root
let close = () => {}
function Probe() {
  api = useConversations(undefined, false, true)
  return null
}
/** Another browser of the same person: it only looks. */
let other: ConversationsApi
let otherRoot: Root | null = null
let closeOther: (() => void) | null = null
function Other() {
  other = useConversations(undefined, false, true)
  return null
}
const TWO = process.env.TWO !== '0'
const rng = (seed: number) => () => {
  seed = (seed * 1664525 + 1013904223) >>> 0
  return seed / 2 ** 32
}
const SLOW = Number(process.env.SLOW ?? 3000)
const RUNS = Number(process.env.RUNS ?? 300)
const FROM = Number(process.env.FROM ?? 0)
const LOG = process.env.SHOW !== undefined

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.useFakeTimers()
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

async function run(seed: number, withFile: boolean) {
  const random = rng(seed + 1)
  const t0 = Date.now()
  const log: string[] = []
  const say = (what: string) => {
    log.push(`${Date.now() - t0} ${what}`)
  }
  localStorage.clear()
  let draft: string | null = withFile ? 'first words' : null
  let files: string[] = withFile ? ['plan'] : []
  const meta = (): SessionMeta =>
    ({
      session_id: 's_1',
      title: 'Parsers',
      description: '',
      status: 'done',
      metadata: {},
      created_at: 1,
      updated_at: 1,
      message_count: 2,
      ...(draft ? { draft } : {}),
      ...(files.length
        ? {
            draft_attachments: files.map((id) => ({
              attachment_id: id,
              name: `${id}.txt`,
              mime: 'text/plain',
              size: 1,
              session_id: 's_1',
              sha256: 'x',
              created_at: 1,
            })),
          }
        : {}),
    }) as SessionMeta
  // Most answers are quick, some take long. The session does things in order.
  const pause = () => (random() < 0.6 ? random() * 60 : random() * SLOW)
  const after = (ms: number) => new Promise<void>((r) => setTimeout(r, ms))
  let turn: Promise<unknown> = Promise.resolve()
  /** The session takes the saves in the order they came. */
  const inTurn = (work: () => void) => {
    const slow = pause()
    turn = turn.then(async () => {
      await after(slow)
      work()
    })
    return turn
  }
  const timedOut = (ms: number, what: string) =>
    new Promise<never>((_, no) =>
      setTimeout(() => no(new Error(`${what} timed out`)), ms),
    )
  vi.mocked(listSessions).mockResolvedValue([meta()])
  vi.mocked(getSession).mockImplementation(async () => {
    say('get asked')
    const work = (async () => {
      await after(pause())
      const answer = meta()
      await after(pause())
      say(`get answered ${JSON.stringify(answer.draft ?? '')}`)
      return answer
    })()
    return Promise.race([work, timedOut(10_000, 'get')])
  })
  vi.mocked(setSessionDraft).mockImplementation(async (_id, text, ids) => {
    say(`set asked ${JSON.stringify(text)} ${ids}`)
    const work = (async () => {
      await inTurn(() => {
        draft = text || null
        if (ids) files = [...ids]
        say(`set done ${JSON.stringify(text)}`)
      })
      await after(pause())
      return { draft, attachments: [] } as never
    })()
    return Promise.race([work, timedOut(5_000, 'set')])
  })
  let newest = 'the first question'
  vi.mocked(fetchTranscriptTail).mockImplementation(async () => {
    say('tail asked')
    await after(pause())
    const text = newest
    await after(pause())
    say('tail answered')
    return {
      items: [
        {
          entry_id: 'e_1',
          message: {
            role: 'user',
            content: [{ type: 'text', text }],
            timestamp: 1,
          },
        },
      ],
      hasMore: false,
    } as never
  })
  const metaNews = async () => {
    say('news of the record')
    await act(async () =>
      news('onMetaUpdated', {
        session_id: 's_1',
        title: 'Parsers',
        description: '',
        metadata: {},
        timestamp: Date.now(),
      }),
    )
  }
  vi.mocked(getIiiClient).mockResolvedValue({
    addConnectionStateListener: (listener: (state: string) => void) => {
      listener('connected')
      return () => {}
    },
  } as never)
  root = createRoot(document.createElement('div'))
  await act(async () => root.render(<Probe />))
  await act(async () => {
    close = api.watchConversation('s_1')
  })
  const wait = (ms: number) =>
    act(async () => void (await vi.advanceTimersByTimeAsync(ms)))
  const text = () => api.getDraftText('s_1') ?? ''
  const ids = () => api.getDraftAttachments('s_1')?.map((a: Attachment) => a.id) ?? []
  let typed = withFile ? 'first words' : ''
  let wrong = ''
  const check = (when: string) => {
    if (!wrong && text() !== typed)
      wrong = `${when}: ${JSON.stringify(text())}, typed ${JSON.stringify(typed)}`
  }
  const write = async (next: string) => {
    // Key by key, as a person does, over what stands there.
    const start = next.length < 3 ? next.length : 3
    for (let n = start; n <= next.length; n += 3) {
      typed = next.slice(0, n)
      await act(async () => api.setDraftText('s_1', typed))
      check('typing')
      await wait(60 + random() * 120)
      check('between keys')
    }
    typed = next
    await act(async () => api.setDraftText('s_1', next))
    say(`typed ${JSON.stringify(next)}`)
  }
  const send = async () => {
    say(`SEND ${JSON.stringify(typed)}`)
    const words = typed
    typed = ''
    await act(async () => {
      api.setDraftAttachments('s_1', [], { reason: 'submit' })
      api.setDraftText('s_1', '')
    })
    void after(random() * 3000).then(metaNews)
    void after(random() * 1500).then(() => {
      newest = words
    })
    void after(random() * 1500).then(async () => {
      await act(async () =>
        news('onStatusChanged', {
          session_id: 's_1',
          status: 'working',
          previous_status: 'idle',
          timestamp: Date.now(),
          session_metadata: {},
        }),
      )
    })
  }
  const leave = async () => {
    if (closeOther) await act(async () => closeOther?.())
    closeOther = null
    if (otherRoot) await act(async () => otherRoot?.unmount())
    otherRoot = null
  }
  /** The other browser loads the page anew, or opens or leaves the chat. */
  const lookThere = async () => {
    vi.mocked(listSessions).mockResolvedValue([meta()])
    if (!otherRoot || random() < 0.5) {
      await leave()
      say(`OTHER loads, the draft is ${JSON.stringify(draft)}`)
      otherRoot = createRoot(document.createElement('div'))
      await act(async () => otherRoot?.render(<Other />))
    } else if (closeOther) {
      say('OTHER leaves the chat')
      await act(async () => closeOther?.())
      closeOther = null
    } else {
      say('OTHER opens the chat')
      await act(async () => {
        closeOther = other.watchConversation('s_1')
        // Its composer reports what it was filled with.
        const filled = other.getDraftText('s_1')
        if (filled) other.setDraftText('s_1', filled)
      })
    }
  }
  let n = 0
  if (TWO) await lookThere()
  if (withFile) {
    await wait(random() * 6000)
    check('opened')
    await send()
  }
  for (let step = 0; step < 7 && !wrong; step++) {
    if (TWO && random() < 0.5) await lookThere()
    const dice = random()
    if (dice < 0.55) await write(`words ${(n += 1)} of this run`)
    else if (dice < 0.8 && typed) await send()
    else if (dice < 0.9) await metaNews()
    else
      await act(async () => void window.dispatchEvent(new Event('focus')))
    await wait(random() < 0.5 ? random() * 1500 : 4500 + random() * 4000)
    check('later')
  }
  await wait(25_000)
  check('at rest')
  if (!wrong && (draft ?? '') !== typed)
    wrong = `the session holds ${JSON.stringify(draft)}, typed ${JSON.stringify(typed)}`
  if (!wrong && withFile && ids().length) wrong = `the file is back: ${ids()}`
  await leave()
  await act(async () => close())
  await act(async () => root.unmount())
  heard.clear()
  // A closed page is gone, with everything it still waited for.
  vi.clearAllTimers()
  return { wrong, log }
}

for (const withFile of [false, true])
  it(`nothing old comes back (${withFile ? 'a draft with a file' : 'empty'})`, async () => {
    const bad: string[] = []
    for (let seed = FROM; seed < FROM + RUNS; seed++) {
      const { wrong, log } = await run(seed, withFile)
      if (!wrong) continue
      bad.push(`${seed}: ${wrong}`)
      if (bad.length === 1 || LOG) console.log(`seed ${seed}\n${log.join('\n')}\n${wrong}`)
    }
    console.log(`${bad.length} of ${RUNS} went wrong\n${bad.slice(0, 12).join('\n')}`)
    expect(bad).toEqual([])
  }, 600_000)
