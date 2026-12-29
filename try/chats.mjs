// Waits until everything runs, then puts the made-up chats and a small project in, once.
import { execFile } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { promisify } from 'node:util'

const run = promisify(execFile)
const { TRY_DIR: DIR, TRY_PORT, TRY_ENGINE_PORT } = process.env
const PROJECT = `${DIR}/projects/harbour-shop`
const DONE = `${DIR}/run/chats-are-in`
const MIN = 60_000
const call = async (id, payload = {}) => {
  const { stdout } = await run(`${DIR}/bin/iii`, ['call', id, '-n', 'try-everything', '--engine', `ws://127.0.0.1:${TRY_ENGINE_PORT}`, '--json', JSON.stringify(payload)], { maxBuffer: 32 << 20 })
  return stdout.trim() ? JSON.parse(stdout) : null
}

/** The stack ended by itself: no use in waiting on. */
function stopped() {
  try {
    process.kill(Number(readFileSync(`${DIR}/compose.pid`, 'utf8')), 0)
    return false
  } catch {
    return true
  }
}

async function until(what, test, minutes = 4) {
  console.log(`Waiting for ${what} …`)
  const end = Date.now() + minutes * MIN
  let last
  while (Date.now() < end) {
    try {
      if (await test()) return
    } catch (error) {
      last = error
    }
    if (stopped()) throw new Error('iii ended by itself.')
    await new Promise((done) => setTimeout(done, 1500))
  }
  throw new Error(`${what[0].toUpperCase()}${what.slice(1)} didn't answer within ${minutes} minutes. ${String(last?.stderr ?? last ?? '').slice(0, 400)}`)
}

process.on('uncaughtException', (error) => {
  console.error(String(error.stderr || error.message).slice(0, 800))
  process.exit(1)
})

await until('the console', async () => (await fetch(`http://127.0.0.1:${TRY_PORT}/`)).ok)
await until('the chats', () => call('session::list', { limit: 1 }))
await until('the made-up model', async () => (await call('router::models::list', {})).models?.length > 0)
if (existsSync(DONE)) process.exit(0)

// A small project with a git history, for the file panel, changes and branches.
if (!existsSync(PROJECT)) {
  mkdirSync(`${PROJECT}/src`, { recursive: true })
  writeFileSync(`${PROJECT}/README.md`, '# Harbour shop\n\nPrices are whole cents, so sums never round.\n\n- `src/cart.ts` adds up the cart\n- `src/orders.ts` lists the orders\n')
  writeFileSync(`${PROJECT}/src/cart.ts`, 'export type Item = { cents: number; count: number }\n\nexport function total(items: Item[]): number {\n  return items.reduce((sum, item) => sum + item.cents * item.count, 0)\n}\n')
  writeFileSync(`${PROJECT}/src/orders.ts`, "export const orders = [\n  { id: 'A-1', cents: 1250 },\n  { id: 'A-2', cents: 480 },\n]\n")
  const git = (...args) => run('git', ['-C', PROJECT, '-c', 'user.name=Sam Example', '-c', 'user.email=sam@example.com', '-c', 'commit.gpgsign=false', ...args])
  await git('init', '-q', '-b', 'main')
  await git('add', '-A')
  await git('commit', '-qm', 'The shop: cart and orders')
  writeFileSync(`${PROJECT}/src/orders.ts`, "export const orders = [\n  { id: 'A-1', cents: 1250 },\n  { id: 'A-2', cents: 480 },\n  { id: 'A-3', cents: 9900 },\n]\n\nexport const open = orders.filter((order) => order.cents > 500)\n")
}

const text = (value) => [{ type: 'text', text: value }]
const says = (value, at) => ({ role: 'user', content: text(value), timestamp: at })
const answers = (value, at) => ({
  role: 'assistant', content: Array.isArray(value) ? value : text(value), model: 'made-up-model', provider: 'llamacpp', stop_reason: 'end', timestamp: at,
  usage: { input: 1840, output: 220, cache_read: 0, cache_write: 0 },
})

const CHATS = [
  ['Count the cart in cents', 9, [
    'The cart shows 12.299999 for three coffees. Where does that come from?',
    'The prices are added as fractions, and fractions like 4.10 have no exact binary form.\n\n**The fix:** count in whole cents and divide once, when the price is shown.\n\n```ts\nexport function total(items: Item[]): number {\n  return items.reduce((sum, item) => sum + item.cents * item.count, 0)\n}\n```\n\nThe change is in `src/cart.ts:3`.',
    'And what happens to the old orders?',
    'They stay right: `src/orders.ts` already keeps cents. Only the page has to divide.\n\n1. `total()` returns cents\n2. The page shows `total / 100` with two digits\n3. Nothing in the stored orders changes',
  ]],
  ['Which way to page the order list', 26, [
    'Compare the ways to load a long order list, as a table please.',
    '| Way | Pages at once | When a new order comes in |\n|---|---:|---|\n| Offset | 50 | rows move, one shows twice |\n| Cursor | 200 | nothing moves |\n| Everything | all | slow from about 5,000 |\n\nI would take the **cursor**: orders come in all day.',
  ]],
  ['Names for the harbour shop', 31, [
    'Five short names for the shop, please.',
    '- Pier Nine\n- Tidehouse\n- The Crate\n- Low Water\n- Knot & Net',
    'Tidehouse it is.',
    'Good choice: short, easy to spell, and it still works if you sell more than fish.',
  ]],
  ['A long chat to scroll', 50, Array.from({ length: 60 }, (_, i) =>
    i % 2 === 0 ? `Question ${i / 2 + 1}: what comes after step ${i / 2 + 1}?` : `Step ${(i + 1) / 2 + 1}. The crates are counted, the list goes to the van, and the next boat is called in.\n\n> Nothing is lost when you scroll up, open another chat and come back.`)],
  ['The delivery times are wrong on Sundays', 75, [
    'On Sundays the shop promises delivery the same day. We are closed on Sundays.',
    'The check asks for "closed today", but the promise is made for **tomorrow** after 6 p.m.\n\n```diff\n- const day = today()\n+ const day = promisedDay(order)\n```\n\nSo a Saturday evening order says "Sunday" today. With the change it says "Monday".',
  ]],
]
for (const [title, hoursAgo, lines] of CHATS.reverse()) {
  const start = Date.now() - hoursAgo * 60 * MIN
  const made = await call('session::create', { title, kind: 'user', metadata: { cwd: PROJECT, fs_scope: { root: PROJECT }, model: 'made-up-model', provider: 'llamacpp' } })
  const id = made.session_id ?? made.meta?.session_id
  await call('session::append-many', { session_id: id, messages: lines.map((line, i) => (i % 2 ? answers : says)(line, start + i * MIN)) })
}
mkdirSync(`${DIR}/run`, { recursive: true })
writeFileSync(DONE, new Date().toISOString())
