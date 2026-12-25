/** The worker's repository rules leave a decision to a person: here a person decides, with a second click. */
import { HostError, type TestHost } from '@iii-dev/native-ui/testing'
import { afterEach, expect, it } from 'vitest'
import { app, called, deck, itemOf, type Json, pressed, type World, world } from './fake'

let host: TestHost
afterEach(() => {
  const { exceptions, violations } = host
  host.dispose()
  expect([exceptions, violations]).toEqual([[], []])
})
const press = (tag: string) => pressed(host, tag)
let asked: Json[] = []
const answers = (yes: boolean, more: Json = {}) => {
  asked = []
  return { ui: { ...more, confirm: (q: unknown) => !!asked.push(q as Json) && yes } }
}
async function item(number: number, w: World, options: Json = answers(true)) {
  host = await app(w, options)
  await host.mount('item', { repo: 'acme/shop', number })
  await host.settle()
}
/** What was written, by the functions it went to. */
const wrote = (): string[] =>
  host.requests
    .filter((r) => r.method === 'call')
    .map((r) => String(r.args.fn ?? r.args.functionId))
    .filter((fn) => /::(rerun|label|edit|close|reopen|comment|merge)(-any)?$/.test(fn))
const relabel = async () => {
  await press('add-label')
  await host.toggle('label-bug')
  await host.press('picked')
  await host.settle()
}
const close = async () => {
  await press('close')
  await press('reason-not-planned')
  await press('close-go')
}

it('what reaches others takes a second click, over the line of the worker', async () => {
  await item(478, world({ rules: true }))
  await close()
  expect(asked).toEqual([
    { title: 'Close #478?', message: 'GitHub: github::issue::close on acme/shop#478', confirm: 'Do it' },
  ])
  expect(wrote()).toEqual(['github::issue::close-any'])
  expect(host.toasts.filter((t) => t.kind === 'error')).toEqual([])
})

it('opening one again takes it too', async () => {
  const w = world({ rules: true })
  const closed = itemOf(w, 478)
  closed.card.state = 'CLOSED'
  Object.assign(closed.can, { close: false, reopen: true })
  await item(478, w)
  await press('reopen')
  expect(asked.map((q) => q.title)).toEqual(['Open #478 again?'])
  expect(wrote()).toEqual(['github::issue::reopen-any'])
})

it('without a yes nothing is written', async () => {
  await item(478, world({ rules: true }), answers(false))
  await close()
  expect(asked).toHaveLength(1)
  expect([wrote(), host.toasts]).toEqual([[], []])
})

it('what can be taken back asks only when a workflow may start with it', async () => {
  const w = world({ rules: true })
  await item(478, w)
  await relabel()
  await press('when')
  await press('when-January')
  expect(asked).toEqual([])
  expect(called(host, 'github::issue::label-any')).toEqual([{ repo: 'acme/shop', number: 478, remove_labels: ['bug'] }])
  expect(wrote()).toEqual(['github::issue::label-any', 'github::issue::edit-any'])
  w.starts = true
  await press('when')
  await press('when-Release 2.4')
  expect(asked.map((q) => q.title)).toEqual(['Change when it goes out?'])
})

it('asks also when it can’t be read what may start', async () => {
  const broken = { 'github::issue::edit-any::describe': new HostError('timeout', 'no') }
  await item(478, world({ rules: true, broken }))
  await press('when')
  await press('when-January')
  expect(asked.map((q) => q.message)).toEqual(['What it may set off could not be read.'])
})

it('a run goes again', async () => {
  await item(482, world({ rules: true }))
  await press('tab-checks')
  await press('run-again')
  expect(asked).toHaveLength(1)
  expect(wrote()).toEqual(['github::run::rerun-any'])
})

it('the sheet of a merge is question enough, but not past a bot that lands there', async () => {
  const merge = async (more: Partial<World>, yes = true) => {
    const w = world({ rules: true, ...more })
    itemOf(w, 477).pull.merge_state = 'CLEAN'
    await item(477, w, answers(yes))
    await press('merge')
    await press('merge-go')
    return w
  }
  const w = await merge({})
  expect(asked).toEqual([])
  expect(called(host, 'github::pr::merge-any')).toMatchObject([
    { repo: 'acme/shop', number: 477, head_sha: itemOf(w, 477).card.pr.head_sha, base: 'main' },
  ])
  expect(wrote()).toEqual(['github::pr::merge-any'])
  host.dispose()
  await merge({ bot: true })
  expect(asked).toEqual([
    { title: 'Merge acme/shop#477 yourself?', message: 'GitHub: github::pr::merge on acme/shop#477', confirm: 'Merge' },
  ])
  expect(wrote()).toEqual(['github::pr::merge-any'])
  host.dispose()
  await merge({ bot: true }, false)
  expect(asked).toHaveLength(1)
  expect(wrote()).toEqual([])
  host.dispose()
  // Nobody can tell whether one does.
  await merge({ broken: { 'github::pr::merge-any::describe': new HostError('timeout', 'no') } }, false)
  expect(asked.map((q) => q.message)).toEqual(['Whether a bot lands there could not be read.'])
  expect(wrote()).toEqual([])
})

const again = async (w: World, options: Json) => {
  await item(482, w, options)
  await press('merge')
  await press('merge-go')
}
const BOTH = ['github::pr::merge-any', 'github::run::rerun-any']

it('running again and then merging is one question, before either', async () => {
  await again(world({ rules: true }), answers(true))
  expect(asked).toEqual([
    {
      title: 'Run e2e phone again, and merge #482 by itself once its checks pass?',
      message: 'GitHub: github::pr::merge on acme/shop#482\n\nGitHub: github::run::rerun on acme/shop#482001',
      confirm: 'Do both',
    },
  ])
  expect(wrote()).toEqual(BOTH)
  expect(host.toasts).toMatchObject([{ text: '#482 goes in when it passes', action: 'Undo' }])
  host.dispose()
  // Also past a bot, and when neither line can be read.
  const silent = (fn: string): [string, HostError] => [`${fn}-any::describe`, new HostError('timeout', 'no')]
  const broken = Object.fromEntries(['github::pr::merge', 'github::run::rerun'].map(silent))
  await again(world({ rules: true, bot: true, broken }), answers(true))
  expect(asked.map((q) => q.message)).toEqual([
    'Whether a bot lands there could not be read.\n\nWhat it may set off could not be read.',
  ])
  expect(wrote()).toEqual(BOTH)
})

it('a no to that leaves nothing behind', async () => {
  const w = world({ rules: true })
  await again(w, answers(false))
  expect(asked).toHaveLength(1)
  expect([wrote(), host.toasts]).toEqual([[], []])
  expect(itemOf(w, 482).pull.auto_method).toBe(null)
})

it('nothing runs again when it does not merge by itself then', async () => {
  const broken = { 'github::pr::merge-any': new HostError('head_moved', 'no') }
  await again(world({ rules: true, broken }), answers(true))
  expect(wrote()).toEqual(['github::pr::merge-any'])
  expect(host.toasts.map((t) => t.text)).toEqual([
    'Couldn’t merge #482: Somebody pushed since you looked. Nothing was sent.',
  ])
})

it('a check that does not run again says that the merge still waits, and offers to undo it', async () => {
  const broken = { 'github::run::rerun-any': new HostError('forbidden', 'Must have admin rights.') }
  let undo = false
  const toast = (t: unknown) => undo && (t as Json).kind === 'error'
  const w = world({ rules: true, broken })
  await again(w, answers(true, { toast }))
  expect(asked).toHaveLength(1)
  expect(host.toasts.at(-1)).toMatchObject({
    text: 'Couldn’t run e2e phone again: GitHub did not allow it. Must have admin rights. #482 still goes in by itself once it passes',
    kind: 'error',
    action: 'Undo',
  })
  expect(wrote()).toEqual(BOTH)
  host.dispose()
  undo = true
  await again(world({ rules: true, broken }), answers(true, { toast }))
  expect(called(host, 'github::pr::disable-auto-merge-any')).toEqual([{ repo: 'acme/shop', number: 482 }])
})

it('without the rules both go as before, with no question', async () => {
  const broken = { 'github::run::rerun': new HostError('forbidden', 'Must have admin rights.') }
  await again(world({ broken }), answers(true))
  expect(asked).toEqual([])
  expect(wrote()).toEqual(['github::pr::merge', 'github::run::rerun'])
  expect(host.toasts.map((t) => [t.text, t.action])).toEqual([
    ['#482 goes in when it passes', 'Undo'],
    ['Couldn’t run e2e phone again: GitHub did not allow it. Must have admin rights.', undefined],
  ])
})

it('where iii opens and merges nothing, that is said to a person', async () => {
  const words = 'acme/shop is on the list of repositories where iii opens and merges nothing. Do it on GitHub yourself.'
  const unread =
    'Whether acme/shop is on the list of repositories where iii opens and merges nothing could not be read. Try again later, or do it on GitHub yourself.'
  for (const [code, said] of [
    ['takes_none', words],
    ['rules_unreadable', unread],
  ]) {
    const no = new HostError(code, 'Give the change to your person instead.')
    const w = world({ rules: true, broken: { 'github::pr::merge-any': no, 'github::issue::create-any': no } })
    itemOf(w, 477).pull.merge_state = 'CLEAN'
    await item(477, w)
    await press('merge')
    await press('merge-go')
    expect(host.toasts.map((t) => t.text)).toEqual([`Couldn’t merge #477: ${said}`])
    host.dispose()
    host = await app(w, answers(true))
    await host.mount('repo', { repo: 'acme/shop' })
    await host.settle()
    await press('new-issue')
    await host.type('issue-title', 'It broke')
    await press('create-issue')
    expect(host.toasts.map((t) => t.text)).toEqual([`Couldn’t open the issue: ${said}`])
    if (code === 'takes_none') host.dispose()
  }
})

it('Home draws no question: it opens the page that asks', async () => {
  host = await app(world({ rules: true }), answers(true))
  await host.mountWidget('stopped', { size: 'S' })
  await host.settle()
  await press('widget-again')
  expect([wrote(), asked]).toEqual([[], []])
  expect(deck(host).at(-1)).toEqual(['item', { repo: 'acme/shop', number: 482, tab: 'checks' }])
})

it('without the rules a write goes where it always went, also when nobody says so', async () => {
  for (const silent of [false, true]) {
    const broken: World['broken'] = silent ? { 'github::info': new HostError('timeout', 'no') } : {}
    await item(478, world({ broken }))
    await relabel()
    await close()
    expect(asked).toEqual([])
    expect(wrote()).toEqual(['github::issue::edit', 'github::issue::close'])
    // Once for the page, and not before each write.
    expect(called(host, 'github::info')).toHaveLength(1)
    if (silent) return
    host.dispose()
  }
})

it('a worker that started again with the rules is found out by its refusal', async () => {
  const w = world()
  await item(478, w)
  w.rules = true
  await press('when')
  await press('when-January')
  expect(host.toasts.map((t) => t.kind)).toEqual(['error'])
  await press('when')
  await press('when-January')
  expect(wrote()).toEqual(['github::issue::edit', 'github::issue::edit-any'])
})
