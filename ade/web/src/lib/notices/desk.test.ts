import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { IN_USE_MS } from './presence'
import { updateNoticeSettings } from './settings'
import {
  closeBrowser,
  emit,
  FakeNotification,
  FakeWindow,
  harness,
  notice,
  openBrowser,
  show,
  sounds,
  systemTitles,
  takeBack,
  wait,
} from './testing'

beforeEach(openBrowser)
afterEach(closeBrowser)

const START_MS = 300

/** A console window the person is in. */
async function inFront(...chats: string[]) {
  const window = new FakeWindow()
  window.chats = chats
  window.focus()
  window.touch()
  await wait(START_MS)
  return window
}

async function behind() {
  const window = new FakeWindow()
  await wait(START_MS)
  return window
}

const both = () => updateNoticeSettings({ mode: 'notifications-and-sound' })
const ids = (window: FakeWindow) => window.toasts().map(({ id }) => id)

describe('where a notice shows', () => {
  it('N11: a toast and one sound in the window in front, no system notice', async () => {
    both()
    const window = await inFront('chat-b')
    const asked = notice()
    show(asked)
    expect(window.toasts()).toEqual([asked])
    await wait(0)
    expect(sounds(window)).toEqual(['completed'])
    expect(systemTitles()).toEqual([])
    expect(harness.shown).toEqual([`n-a:${asked.revision}`])
  })

  it('N11: another device rings, so this one is silent and shows nothing', async () => {
    const window = await inFront()
    show(notice(), { ring: 'the laptop' })
    await wait(5_000)
    expect(window.toasts()).toEqual([])
    expect(sounds(window)).toEqual([])
    expect(harness.shown).toEqual([])
  })

  it('N12: with no window in front the system says it, once', async () => {
    both()
    const window = await behind()
    const asked = notice()
    show(asked)
    await wait(0)
    expect(systemTitles()).toEqual(['A chat needs you'])
    expect(FakeNotification.up[0].options).toMatchObject({
      silent: true,
      requireInteraction: true,
    })
    expect(sounds(window)).toEqual(['completed'])
    expect(harness.shown).toEqual([`n-a:${asked.revision}`])
  })

  it('N36: without a phone every open console shows it, silent but for one', async () => {
    const window = await inFront()
    const asked = notice()
    show(asked, { ring: 'the laptop', show_on: 'all' })
    expect(window.toasts()).toEqual([asked])
    await wait(60_000)
    expect(window.toasts()).toEqual([asked])
    expect(sounds(window)).toEqual([])
  })

  it('N10: the chat is on screen and in use: no toast, no sound', async () => {
    const window = await inFront('chat-a')
    const done = notice({ kind: 'done' })
    show(done)
    await wait(0)
    expect(window.toasts()).toEqual([])
    expect(sounds(window)).toEqual([])
    // Seen, and the harness knows.
    expect(harness.shown).toEqual([`n-a:${done.revision}`])
  })

  it('N10: a question in the chat on screen makes no sound either', async () => {
    const window = await inFront('chat-a')
    const asked = notice()
    show(asked)
    await wait(0)
    expect(sounds(window)).toEqual([])
    expect(harness.shown).toEqual([`n-a:${asked.revision}`])
  })

  it('N10: on screen, but nobody has touched it for a minute: it is not seen', async () => {
    const window = await inFront('chat-a')
    await wait(IN_USE_MS)
    show(notice())
    await wait(0)
    expect(sounds(window)).toEqual(['completed'])
    expect(harness.shown).toEqual([])
  })

  it('N36: what needs the person is back once they leave the chat unsettled', async () => {
    const window = await inFront('chat-a')
    const asked = notice()
    show(asked)
    expect(window.toasts()).toEqual([])
    window.show('chat-b')
    expect(window.toasts()).toEqual([asked])
    window.show('chat-a')
    expect(window.toasts()).toEqual([])
  })

  it('opens the chat: what it said is seen, and stays gone', async () => {
    const window = await inFront('chat-b')
    show(notice({ kind: 'done' }))
    expect(window.toasts()).toHaveLength(1)
    window.show('chat-a')
    window.show('chat-b')
    expect(window.toasts()).toEqual([])
  })

  it('N24: the settings over a chat do not count as seeing it', async () => {
    const window = await inFront('chat-a')
    window.covered = true
    window.notices.look()
    show(notice({ kind: 'done' }))
    expect(window.toasts()).toHaveLength(1)
  })
})

describe('one voice per browser', () => {
  it('N14: two windows, one toast in the one in front, one sound', async () => {
    both()
    const back = await behind()
    const front = await inFront()
    show(notice())
    await wait(5_000)
    expect(ids(front)).toEqual(['n-a'])
    expect(back.toasts()).toEqual([])
    expect(sounds(front, back)).toHaveLength(1)
    expect(FakeNotification.made).toBe(0)
    expect(harness.shown).toHaveLength(1)
  })

  it('N14: two windows behind another app, one system notice, one sound', async () => {
    both()
    const windows = [await behind(), await behind()]
    show(notice())
    await wait(5_000)
    expect(FakeNotification.made).toBe(1)
    expect(sounds(...windows)).toHaveLength(1)
    expect(harness.shown).toHaveLength(1)
  })

  it('N14: a window nobody has clicked in leaves the sound to the other', async () => {
    const mute = await behind()
    mute.audible = false
    const other = await behind()
    show(notice())
    await wait(0)
    expect(sounds(mute, other)).toEqual(['completed'])
  })

  it('N14: the toast moves with the person to the other window', async () => {
    const one = await inFront()
    const two = await behind()
    show(notice())
    expect(ids(one)).toEqual(['n-a'])
    two.focus()
    await wait(0)
    expect(one.toasts()).toEqual([])
    expect(ids(two)).toEqual(['n-a'])
  })

  it('N14: closed while it speaks, the other window goes on, without a second sound', async () => {
    both()
    const one = await inFront()
    const two = await behind()
    show(notice())
    await wait(0)
    expect(sounds(one, two)).toHaveLength(1)
    one.close()
    await wait(3_000)
    // Nobody is in front any more, so the system has to say it.
    expect(systemTitles()).toEqual(['A chat needs you'])
    two.focus()
    expect(ids(two)).toEqual(['n-a'])
    expect(systemTitles()).toEqual([])
    expect(sounds(one, two)).toHaveLength(1)
  })

  it('N14: closed with its system notice up, the other window puts it up again', async () => {
    both()
    const one = await behind()
    const two = await behind()
    show(notice())
    await wait(0)
    expect(FakeNotification.made).toBe(1)
    one.close()
    await wait(3_000)
    expect(systemTitles()).toEqual(['A chat needs you'])
    FakeNotification.up[0].click()
    expect(two.opened).toHaveLength(1)
  })

  it('N14: a window that has gone says nothing afterwards', async () => {
    both()
    const one = await behind()
    const two = await behind()
    show(notice())
    await wait(0)
    one.close()
    await wait(100)
    two.close()
    await wait(5_000)
    expect(systemTitles()).toEqual([])
    expect(two.toasts()).toEqual([])
  })

  it('N32: the window in front has crashed: another one says it', async () => {
    both()
    const front = await inFront()
    const back = await behind()
    front.crash()
    show(notice())
    await wait(2_000)
    expect(systemTitles()).toEqual(['A chat needs you'])
    expect(harness.shown).toHaveLength(1)
    expect(sounds(back)).toEqual(['completed'])
  })

  it('N14: the window in front hears it late: no system notice over it', async () => {
    both()
    const front = await inFront()
    await behind()
    const asked = notice()
    const { hear } = front
    front.hear = () => {}
    show(asked)
    await wait(3_000)
    expect(FakeNotification.made).toBe(0)
    hear({ op: 'show', notice: asked, show_on: 'all' })
    expect(front.toasts()).toEqual([asked])
  })

  it('N14: the window behind hears it last: nothing is said twice', async () => {
    both()
    const front = await inFront()
    const back = await behind()
    const done = notice({ kind: 'done' })
    const { hear } = back
    back.hear = () => {}
    show(done)
    front.toasts()
    await wait(100)
    front.notices.desk.dismiss(done)
    await wait(100)
    hear({ op: 'show', notice: done, ring: harness.presents[0].device_id })
    await wait(3_000)
    expect(back.toasts()).toEqual([])
    expect(FakeNotification.made).toBe(0)
    expect(sounds(front, back)).toHaveLength(1)
  })
})

describe('replaced, taken back, repeated', () => {
  it('N16: a second event of the same chat takes the place of the first', async () => {
    both()
    const window = await inFront()
    show(notice({ kind: 'done' }))
    const newer = notice({ kind: 'failed' })
    show(newer)
    expect(window.toasts()).toEqual([newer])
    window.blur()
    await wait(0)
    show(notice())
    await wait(0)
    show(notice({ kind: 'limit' }))
    await wait(0)
    expect(systemTitles()).toEqual(['A chat has reached its limit'])
  })

  it('N16: an older one that comes late changes nothing', async () => {
    const window = await inFront()
    const older = notice()
    const newer = notice({ kind: 'failed' })
    show(newer)
    show(older)
    expect(window.toasts()).toEqual([newer])
  })

  it('N16: its next notice is for another device: the old one goes here', async () => {
    const window = await inFront()
    show(notice({ kind: 'done' }))
    show(notice(), { ring: 'the laptop' })
    expect(window.toasts()).toEqual([])
  })

  it('N17: settled on another device: toast and system notice go', async () => {
    both()
    const window = await inFront()
    const asked = notice()
    show(asked)
    takeBack(asked)
    expect(window.toasts()).toEqual([])
    window.blur()
    await wait(0)
    const again = notice()
    show(again)
    await wait(0)
    expect(systemTitles()).toHaveLength(1)
    takeBack(again)
    expect(systemTitles()).toEqual([])
  })

  it('N17: taken back before it was drawn: nothing shows, nothing sounds', async () => {
    both()
    const window = await behind()
    const asked = notice()
    show(asked)
    takeBack(asked)
    await wait(5_000)
    expect(FakeNotification.made).toBe(0)
    expect(sounds(window)).toEqual([])
    expect(harness.shown).toEqual([])
  })

  it('N17: the take-back comes first, the notice after it', async () => {
    const window = await inFront()
    const asked = notice()
    takeBack(asked)
    show(asked)
    await wait(0)
    expect(window.toasts()).toEqual([])
    expect(sounds(window)).toEqual([])
    // The next question of that chat is a new one.
    show(notice())
    expect(window.toasts()).toHaveLength(1)
  })

  it('N18: the same event twice: one toast, one sound, one "shown"', async () => {
    const window = await inFront()
    const asked = notice()
    show(asked)
    show(asked)
    await wait(1_000)
    show(asked)
    await wait(1_000)
    expect(window.toasts()).toEqual([asked])
    expect(window.toasts()).toEqual([asked])
    expect(sounds(window)).toHaveLength(1)
    expect(harness.shown).toHaveLength(1)
  })

  it('N18: closed by the person, the same event does not bring it back', async () => {
    const window = await inFront()
    const asked = notice()
    show(asked)
    window.notices.desk.dismiss(asked)
    show(asked)
    window.reload()
    harness.open = [asked]
    await wait(1_000)
    expect(window.toasts()).toEqual([])
  })
})

describe('away and back', () => {
  it('N18: a reload with notices open: they are back, without a sound', async () => {
    const window = await inFront()
    const asked = notice()
    show(asked)
    await wait(0)
    harness.open = [asked]
    window.reload()
    await wait(START_MS)
    show(asked)
    await wait(0)
    expect(window.toasts()).toEqual([asked])
    expect(sounds(window)).toHaveLength(1)
  })

  it('N18: the page behind another app reloads: the system notice is up again', async () => {
    both()
    const window = await behind()
    const asked = notice()
    show(asked)
    await wait(0)
    harness.open = [asked]
    window.reload()
    expect(systemTitles()).toEqual([])
    await wait(START_MS)
    expect(systemTitles()).toEqual(['A chat needs you'])
    expect(sounds(window)).toHaveLength(1)
  })

  it('N18: the connection was gone: what was settled meanwhile goes, what came is there', async () => {
    const window = await inFront()
    const asked = notice()
    show(asked)
    await wait(0)
    window.connection('reconnecting')
    const failed = notice({ id: 'n-b', session_id: 'chat-b', kind: 'failed' })
    harness.open = [failed]
    window.connection('connected')
    await wait(0)
    expect(window.toasts()).toEqual([failed])
    expect(sounds(window)).toHaveLength(1)
  })

  it('N36: a second window learns what is open too, and has it once it is in front', async () => {
    const one = await inFront()
    const asked = notice()
    show(asked)
    const two = await behind()
    await wait(1_000)
    expect(two.toasts()).toEqual([])
    two.focus()
    await wait(0)
    expect(two.toasts()).toEqual([asked])
    expect(sounds(one, two)).toHaveLength(1)
  })

  it('N20: one line for a night, from the first answer', async () => {
    harness.open = [
      notice({ kind: 'done', chats: ['chat-a', 'chat-b', 'chat-c'] }),
    ]
    const window = await inFront()
    expect(window.toasts()).toEqual(harness.open)
  })

  it('N18: an answer older than the notice does not take it away', async () => {
    const window = await inFront()
    const asked = notice()
    const mark = window.notices.desk.mark()
    show(asked)
    window.notices.desk.reconcile([], mark, false)
    expect(window.toasts()).toEqual([asked])
    window.notices.desk.reconcile([], window.notices.desk.mark(), false)
    expect(window.toasts()).toEqual([])
  })

  it('N11: a beat does not bring what another device shows', async () => {
    const window = await inFront()
    harness.open.push(notice())
    await wait(40_000)
    expect(harness.presents.length).toBeGreaterThan(1)
    expect(window.toasts()).toEqual([])
  })
})

describe('choices and permission', () => {
  it('N28: off: no toast, no sound, nothing confirmed', async () => {
    updateNoticeSettings({ mode: 'off' })
    const window = await inFront()
    show(notice())
    await wait(5_000)
    expect(window.toasts()).toEqual([])
    expect(sounds(window)).toEqual([])
    expect(harness.shown).toEqual([])
  })

  it('N28: who changes nothing hears the sound and gets no system notice', async () => {
    const window = await behind()
    show(notice({ kind: 'failed' }))
    await wait(0)
    expect(sounds(window)).toEqual(['failed'])
    expect(FakeNotification.made).toBe(0)
    expect(harness.shown).toHaveLength(1)
  })

  it('N28: notifications only: no sound', async () => {
    updateNoticeSettings({ mode: 'notifications' })
    const window = await behind()
    show(notice())
    await wait(0)
    expect(systemTitles()).toHaveLength(1)
    expect(sounds(window)).toEqual([])
  })

  it('N28: only when a chat needs me: "done" stays quiet, a failure does not', async () => {
    updateNoticeSettings({ onlyNeedsYou: true })
    const window = await inFront()
    show(notice({ kind: 'done' }))
    await wait(0)
    expect(window.toasts()).toEqual([])
    expect(sounds(window)).toEqual([])
    show(notice({ kind: 'failed' }))
    expect(window.toasts()).toHaveLength(1)
  })

  it('N27: the permission is taken away: the sound still works, nothing is made', async () => {
    both()
    const window = await behind()
    FakeNotification.permission = 'denied'
    const asked = notice()
    show(asked)
    await wait(0)
    expect(FakeNotification.made).toBe(0)
    expect(sounds(window)).toEqual(['completed'])
    expect(harness.shown).toEqual([`n-a:${asked.revision}`])
  })

  it('N27: a browser without Notification still has the toast and the sound', async () => {
    both()
    vi.stubGlobal('Notification', undefined)
    const window = await inFront()
    show(notice())
    await wait(0)
    expect(window.toasts()).toHaveLength(1)
    expect(sounds(window)).toHaveLength(1)
    expect(harness.presents.at(-1)?.shows.system).toBe(false)
  })

  it('N32: a browser that refuses its own notice does not claim to have shown it', async () => {
    updateNoticeSettings({ mode: 'notifications' })
    FakeNotification.broken = true
    await behind()
    await behind()
    show(notice())
    await wait(5_000)
    // Neither of them counts it as said.
    expect(FakeNotification.tried).toBe(2)
    expect(harness.shown).toEqual([])
  })
})

describe('what it says, and the click', () => {
  it('N21, N22: no name unless the page has one to give', async () => {
    both()
    const window = await behind()
    show(notice())
    await wait(0)
    expect(FakeNotification.up[0].options.body).toBeUndefined()
    window.names = { 'chat-a': 'Groceries' }
    show(notice())
    await wait(0)
    expect(FakeNotification.up[0].options.body).toBe('Groceries')
    // Of everything it was sent, nothing else is in it.
    expect(JSON.stringify(FakeNotification.up[0].options)).not.toContain(
      'chat-a',
    )
  })

  it('N24: a click brings the window and the chat, and the notice is gone', async () => {
    both()
    const window = await behind()
    const asked = notice()
    show(asked)
    await wait(0)
    FakeNotification.up[0].click()
    await wait(0)
    expect(window.focus).toHaveBeenCalled()
    expect(window.opened).toEqual([asked])
    expect(systemTitles()).toEqual([])
    expect(window.toasts()).toEqual([])
  })

  it('back at the console the system notice goes, the toast has it', async () => {
    both()
    const window = await behind()
    const asked = notice()
    show(asked)
    await wait(0)
    expect(window.toasts()).toEqual([])
    window.focus()
    expect(systemTitles()).toEqual([])
    expect(window.toasts()).toEqual([asked])
  })

  it('ignores an event for a kind it does not know', async () => {
    const { parseNoticeEvent } = await import('./harness')
    expect(
      parseNoticeEvent({ op: 'show', notice: { ...notice(), kind: 'new' } }),
    ).toBeNull()
    expect(parseNoticeEvent({ op: 'later', notice: notice() })).toBeNull()
    emit({ op: 'take-back', notice: notice() })
  })
})
