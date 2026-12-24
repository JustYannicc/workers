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
