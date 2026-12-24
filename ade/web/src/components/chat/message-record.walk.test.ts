// @vitest-environment jsdom
import { beforeEach, expect, it } from 'vitest'
import type { Attachment } from '@/types/chat'
import { type MessageChange, messagesToAsk } from './message-record'
import {
  forgetMessageRecordsForTests,
  messageRecordsOf,
} from './message-record-store'

type Bare<T> = T extends { composer: unknown } ? Omit<T, 'composer'> : T

/**
 * A person, a harness and a connection that do things in any order. Every
 * word the person writes is a new one, so at the end each can be looked for:
 * none may be gone, and none may stand in the composer twice.
 */

/** Always the same walks: a failure names the one to repeat. */
function dice(seed: number) {
  let state = seed
  return (sides: number) => {
    state = (state * 1_103_515_245 + 12_345) % 2_147_483_648
    return Math.floor((state / 2_147_483_648) * sides)
  }
}

type Fate = 'arrives' | 'late' | 'never'

function walk(seed: number, steps: number): string[] {
  window.sessionStorage.clear()
  forgetMessageRecordsForTests()
  const roll = dice(seed)
  const log: string[] = []
  let composer = ''
  let saved = ''
  let written = 0
  let sent = 0
  /** Calls without an answer. */
  let calls: { id: string; text: string; fate: Fate }[] = []
  /** Reported as failed, but still on their way. */
  const late: { id: string; text: string }[] = []
  let queue: { id: string; text: string }[] = []
  const chat: { id: string; text: string }[] = []
  /** Words the person deleted somewhere: they may be gone. */
  const deleted = new Set<string>()
  /** Words the person was told are in the chat as well. */
  const told = new Set<string>()
  /** Words an old draft shows again after a reload: it was saved half written
   *  and then sent whole, or deleted and not saved since. They stand there
   *  beside the message. Seen at once, and nothing is lost by it. */
  const oldDraft = new Set<string>()
  const words = (text: string): string[] => text.match(/w\d+/g) ?? []
  let wrong: string | undefined

  const change = (event: Bare<MessageChange>) => {
    const records = messageRecordsOf('s').get()
    const step = messageRecordsOf('s').change({
      ...event,
      composer: { text: composer, attachments: [] },
    } as MessageChange)
    if (step.composer) composer = step.composer.text
    for (const { id } of step.arrivedAfterAll) {
      const text = records.find((r) => r.id === id)?.text ?? ''
      for (const word of words(text)) told.add(word)
    }
    for (const { id, sure } of step.returned) {
      const text = records.find((r) => r.id === id)?.text ?? ''
      if (!sure) for (const word of words(text)) told.add(word)
    }
  }
  const received = (id: string) => change({ kind: 'received', ids: [id] })
  const answer = (id: string) => {
    if (queue.some((m) => m.id === id)) received(id)
    else if (chat.some((m) => m.id === id)) {
      change({ kind: 'in-chat', ids: [id] })
    } else change({ kind: 'not-sent', id, sure: true })
  }
  const settleCall = (fails: boolean) => {
    const call = calls.shift()
    if (!call) return
    if (call.fate === 'arrives') queue.push(call)
    if (call.fate === 'late') late.push(call)
    log.push(`${call.id} ${call.fate}${fails ? ', call fails' : ''}`)
    if (call.fate === 'arrives' && !fails) received(call.id)
    else if (roll(2)) answer(call.id)
    else change({ kind: 'not-sent', id: call.id, sure: false })
  }
  const deeds: (() => void)[] = [
    () => {
      written += 1
      composer = [composer, `w${written}`].filter(Boolean).join(' ')
      log.push(`writes w${written}`)
    },
    () => {
      if (!composer) return
      sent += 1
      const message = { id: `m${sent}`, text: composer, attachments: [] }
      composer = ''
      log.push(`sends ${message.id}: ${message.text.replace(/\n+/g, ' / ')}`)
      change({ kind: 'sent', message, fromComposer: true })
      const fate = (['arrives', 'late', 'never'] as const)[roll(3)]
      calls.push({ ...message, fate })
    },
    () => settleCall(roll(2) === 0),
    () => {
      const message = late.shift()
      if (!message) return
      log.push(`${message.id} arrives late`)
      queue.push(message)
      if (roll(2)) received(message.id)
    },
    () => {
      const message = queue.shift()
      if (!message) return
      log.push(`${message.id} goes to the chat`)
      chat.push(message)
      change({ kind: 'in-chat', ids: [message.id] })
      // The answer to its call, or an older reading of the queue.
      if (roll(2)) received(message.id)
    },
    () => {
      if (queue.length === 0) return
      const sure = roll(3) > 0
      const taken = queue
      if (sure || roll(2)) queue = []
      log.push(`takes back ${taken.map((m) => m.id)}${sure ? '' : ', unsure'}`)
      change({
        kind: 'taken-back',
        messages: taken.map((m) => ({ ...m, attachments: [], sure })),
      })
      const open = messageRecordsOf('s')
        .get()
        .filter((r) => r.state === 'out' || r.state === 'unsure')
      const elsewhere = [
        composer,
        ...[...open, ...queue, ...chat, ...late].map((m) => m.text),
      ]
      for (const word of taken.flatMap((m) => words(m.text))) {
        if (!elsewhere.some((text) => words(text).includes(word))) {
          wrong ??= `SWALLOWED ${word}`
        }
      }
    },
    () => {
      for (const { id } of messagesToAsk(messageRecordsOf('s').get())) {
        log.push(`asks for ${id}`)
        answer(id)
      }
    },
    () => {
      saved = composer
      change({ kind: 'draft-saved' })
      log.push('draft saved')
    },
    () => {
      log.push(`reloads with: ${saved.replace(/\n+/g, ' / ')}`)
      // What was typed since is lost with the page, records or not.
      const carried = new Set(
        messageRecordsOf('s')
          .get()
          .flatMap((r) => words(r.text)),
      )
      for (const word of words(composer)) {
        if (!carried.has(word) && !saved.includes(word)) deleted.add(word)
      }
      for (const { text } of messageRecordsOf('s').get()) {
        if (text === saved) continue
        for (const word of words(text)) {
          if (words(saved).includes(word)) oldDraft.add(word)
        }
      }
      for (const word of words(saved)) {
        if (deleted.has(word)) oldDraft.add(word)
      }
      composer = saved
      late.push(...calls.filter((c) => c.fate === 'late'))
      queue.push(...calls.filter((c) => c.fate === 'arrives'))
      calls = []
      forgetMessageRecordsForTests()
      change({ kind: 'draft-loaded' })
    },
    () => {
      if (!composer || roll(3)) return
      log.push('deletes the draft')
      for (const word of words(composer)) deleted.add(word)
      composer = ''
    },
    () => {
      const message = queue[roll(Math.max(queue.length, 1))]
      if (!message || roll(3)) return
      log.push(`removes ${message.id}`)
      for (const word of words(message.text)) deleted.add(word)
      queue = queue.filter((m) => m !== message)
      change({ kind: 'removed', id: message.id })
    },
  ]
  for (let i = 0; i < steps; i += 1) deeds[roll(deeds.length)]()
  if (wrong) return [...log, wrong]

  log.push('— everything is answered —')
  while (calls.length > 0) settleCall(false)
  for (const { id } of messagesToAsk(messageRecordsOf('s').get())) answer(id)
  // The console reads the queue and the chat anew.
  change({ kind: 'received', ids: queue.map((m) => m.id) })
  change({ kind: 'in-chat', ids: chat.map((m) => m.id) })
  const inChat = [...chat, ...queue].map((m) => m.text).join('\n')
  const has = (text: string, word: string) =>
    words(text).filter((w) => w === word).length
  for (let i = 1; i <= written; i += 1) {
    const word = `w${i}`
    const there = has(composer, word)
    const sentTimes = has(inChat, word)
    if (there + sentTimes === 0 && !deleted.has(word)) {
      return [...log, `LOST ${word}`]
    }
    if (oldDraft.has(word)) continue
    if (there > 1) return [...log, `TWICE in the composer: ${word}`]
    if (there > 0 && sentTimes > 0 && !told.has(word)) {
      return [...log, `NOT SAID that ${word} is in the chat as well`]
    }
    if (sentTimes > 1 && !told.has(word)) {
      return [...log, `NOT SAID that ${word} is in the chat twice`]
    }
  }
  change({ kind: 'draft-saved' })
  change({ kind: 'in-chat', ids: [...chat, ...queue].map((m) => m.id) })
  const left = messageRecordsOf('s').get()
  const unfinished = left.find((r) =>
    ['out', 'unsure', 'received'].includes(r.state),
  )
  if (unfinished) return [...log, `LEFT OVER ${JSON.stringify(unfinished)}`]
  return []
}

const WALKS = 4_000

beforeEach(() => window.sessionStorage.clear())

/**
 * The same, with short messages that are equal or stand in one another, every
 * other one with a file of its own. Nothing is typed without being sent, so of
 * every word and file there must be at least as many at the end, but for what
 * the person took out themselves.
 */
function walkOfEqualOnes(seed: number, steps: number): string[] {
  window.sessionStorage.clear()
  forgetMessageRecordsForTests()
  const roll = dice(seed)
  const log: string[] = []
  type Content = { text: string; attachments: Attachment[] }
  type Sent = Content & { id: string }
  let composer: Content = { text: '', attachments: [] }
  let saved = composer
  let sent = 0
  let calls: (Sent & { arrives: boolean })[] = []
  let queue: Sent[] = []
  const chat: Sent[] = []
  const written: string[] = []
  const files: string[] = []
  const takenOut = new Set<string>()
  const tokens = (text: string) => text.match(/\p{L}+/gu) ?? []

  const change = (event: Bare<MessageChange>) => {
    const step = messageRecordsOf('s').change({
      ...event,
      composer,
    } as MessageChange)
    if (step.composer) composer = step.composer
  }
  const enter = (content: Content) => {
    sent += 1
    const message = { id: `m${sent}`, ...content }
    composer = { text: '', attachments: [] }
    const names = message.attachments.map((a) => a.id)
    log.push(`sends ${message.id}: ${JSON.stringify(message.text)} ${names}`)
    change({ kind: 'sent', message, fromComposer: true })
    calls.push({ ...message, arrives: roll(2) === 0 })
  }
  const answer = (id: string) => {
    if (queue.some((m) => m.id === id)) change({ kind: 'received', ids: [id] })
    else if (chat.some((m) => m.id === id)) {
      change({ kind: 'in-chat', ids: [id] })
    } else change({ kind: 'not-sent', id, sure: true })
  }
  const settleCall = () => {
    const call = calls.shift()
    if (!call) return
    if (call.arrives) queue.push(call)
    const isKnown = roll(2) === 0
    log.push(`${call.id} arrives: ${call.arrives}, known: ${isKnown}`)
    if (isKnown) answer(call.id)
    else change({ kind: 'not-sent', id: call.id, sure: false })
  }
  const askAll = () => {
    for (const { id } of messagesToAsk(messageRecordsOf('s').get())) {
      log.push(`asks for ${id}`)
      answer(id)
    }
  }
  const deeds: (() => void)[] = [
    () => {
      if (composer.text || composer.attachments.length > 0) return
      const text = ['go', 'go on', 'and go', ''][roll(4)]
      written.push(...tokens(text))
      if (text && roll(2)) {
        enter({ text, attachments: [] })
        return
      }
      const id = `f${files.length + 1}`
      files.push(id)
      const file = { id, name: id, size: 1, type: 'text/plain' }
      enter({ text, attachments: [{ ...file, attachmentId: `srv-${id}` }] })
    },
    () => {
      if (composer.text || composer.attachments.length > 0) enter(composer)
    },
    () => {
      if (!composer.text) return
      log.push('writes more')
      composer = { ...composer, text: `${composer.text} please` }
    },
    () => {
      const file = composer.attachments[0]
      if (!file || roll(3)) return
      log.push(`takes out ${file.id}`)
      takenOut.add(file.id)
      composer = { ...composer, attachments: composer.attachments.slice(1) }
    },
    () => {
      const message = queue[0]
      if (!message || roll(3)) return
      log.push(`changes ${message.id}`)
      const text = `${message.text} now`.trim()
      queue = queue.map((m) => (m === message ? { ...m, text } : m))
      change({ kind: 'edited', id: message.id, text })
    },
    settleCall,
    () => {
      const message = queue.shift()
      if (!message) return
      log.push(`${message.id} goes to the chat`)
      chat.push(message)
      change({ kind: 'in-chat', ids: [message.id] })
    },
    () => {
      const all = roll(2) === 0
      const taken = all ? queue : queue.splice(roll(queue.length || 1), 1)
      if (all) queue = []
      if (taken.length === 0) return
      log.push(`takes back ${taken.map((m) => m.id)}`)
      change({
        kind: 'taken-back',
        messages: taken.map((m) => ({ ...m, sure: true })),
      })
    },
    askAll,
    () => {
      log.push('draft saved')
      saved = composer
      change({ kind: 'draft-saved' })
    },
    () => {
      log.push(`reloads with: ${JSON.stringify(saved.text)}`)
      composer = saved
      queue.push(...calls.filter((c) => c.arrives))
      calls = []
      forgetMessageRecordsForTests()
      change({ kind: 'draft-loaded' })
    },
  ]
  for (let i = 0; i < steps; i += 1) {
    deeds[roll(deeds.length)]()
    const chips = composer.attachments.map((a) => a.id)
    if (new Set(chips).size < chips.length) {
      return [...log, `TWICE in the composer: ${chips}`]
    }
  }
  while (calls.length > 0) settleCall()
  askAll()
  const all = [composer, ...queue, ...chat]
  const there = all.flatMap((m) => tokens(m.text))
  for (const word of new Set(written)) {
    const count = (list: string[]) => list.filter((w) => w === word).length
    if (count(there) < count(written)) {
      return [
        ...log,
        `LOST ${word}: ${count(there)} of ${count(written)}, composer ${JSON.stringify(composer.text)}`,
      ]
    }
  }
  const lost = files.find(
    (id) =>
      !takenOut.has(id) &&
      !all.some((m) => m.attachments.some((a) => a.id === id)),
  )
  return lost ? [...log, `LOST ${lost}`] : []
}

function failuresOf(walks: (seed: number, steps: number) => string[]): string {
  const failures: string[][] = []
  for (let seed = 1; seed <= WALKS; seed += 1) {
    const failure = walks(seed, 6 + (seed % 40))
    if (failure.length > 0) failures.push([`walk ${seed}`, ...failure])
  }
  if (failures.length === 0) return ''
  const shortest = failures
    .sort((a, b) => a.length - b.length)
    .slice(0, 3)
    .map((f) => f.join('\n  '))
  return `${failures.length} of ${WALKS} fail, the shortest:\n${shortest.join('\n\n')}`
}

it('loses no word and doubles none, whatever happens in between', () => {
  expect(failuresOf(walk)).toBe('')
})

it('loses none of several equal messages, nor their files', () => {
  expect(failuresOf(walkOfEqualOnes)).toBe('')
})
