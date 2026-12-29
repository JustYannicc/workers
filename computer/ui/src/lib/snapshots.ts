import type { ExtensionIii, Host } from '@iii-dev/console-ui'

/**
 * SnapShots: a person presses a shortcut in any app, and the picture of its
 * front window lands in the draft of the chat they used last. Never sent.
 *
 * Every open page hears of a new one and asks for it; the worker gives it to
 * the page used last. A page that opens later asks for those still waiting.
 */

export const ON_SNAPSHOT_FUNCTION_ID = 'computer::on-snapshot'
export const SNAPSHOTS_WAITING_FUNCTION_ID = 'computer::snapshots::waiting'
export const SNAPSHOTS_CLAIM_FUNCTION_ID = 'computer::snapshots::claim'
export const SNAPSHOTS_READ_FUNCTION_ID = 'computer::snapshots::read'
export const SNAPSHOTS_DONE_FUNCTION_ID = 'computer::snapshots::done'

const HANDLER = 'iii::computer-ui::snapshot'
const NAME_LENGTH = 80
/** A page that opens has its chat on screen by then. */
const SETTLED_MS = 1_500
/** Another page that got one and vanished has lost it by then (a minute). */
const RELEASED_MS = 61_000
const ALONE = /^#\/(worker\/|traces)/

export interface Claimed {
  app: string
  title: string
  mime: string
  size: number
  text: string | null
}

/** `Notes – Shopping`, fit for a file: what the draft shows on the picture. */
export function snapshotName({ app, title }: Pick<Claimed, 'app' | 'title'>): string {
  const parts = [app, title]
    .map((part) =>
      part
        .replace(/[\p{Cc}/\\:*?"<>|]+/gu, ' ')
        .replace(/\s+/g, ' ')
        .trim(),
    )
    .filter((part, i, all) => part !== '' && all.indexOf(part) === i)
  const name = Array.from(parts.join(' – ')).slice(0, NAME_LENGTH).join('').trim()
  return name || 'SnapShot'
}

function bytesOf(base64: string): Uint8Array<ArrayBuffer> {
  const text = atob(base64)
  const bytes = new Uint8Array(text.length)
  for (let i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i)
  return bytes
}

/**
 * The files of a SnapShot if this page gets it; `null` when another one does,
 * or it is gone. Throws when it can't be read to its end: the worker then
 * offers it again.
 */
export async function claimSnapshot(
  iii: Pick<ExtensionIii, 'call'>,
  id: string,
  usedMsAgo: number | undefined,
): Promise<File[] | null> {
  const { snapshot } = await iii.call<{ snapshot?: Claimed | null }>(SNAPSHOTS_CLAIM_FUNCTION_ID, {
    id,
    ...(usedMsAgo === undefined ? {} : { used_ms_ago: Math.max(0, Math.round(usedMsAgo)) }),
  })
  if (!snapshot) return null
  const parts: Uint8Array<ArrayBuffer>[] = []
  let got = 0
  while (got < snapshot.size) {
    const { data } = await iii.call<{ data: string }>(SNAPSHOTS_READ_FUNCTION_ID, { id, offset: got })
    const part = bytesOf(data)
    if (part.length === 0) throw new Error('the SnapShot ended early')
    parts.push(part)
    got += part.length
  }
  const name = snapshotName(snapshot)
  const files = [new File(parts, `${name}.${snapshot.mime === 'image/jpeg' ? 'jpg' : 'png'}`, { type: snapshot.mime })]
  if (snapshot.text) files.push(new File([snapshot.text], `${name}.txt`, { type: 'text/plain' }))
  return files
}

/** When the person last used this page, over a reload too. */
function lastUse() {
  const KEY = 'computer-ui:snapshots:used-at'
  let at = 0
  let saved = 0
  try {
    at = saved = Number(sessionStorage.getItem(KEY)) || 0
  } catch {
    // Without storage it starts anew.
  }
  return {
    now() {
      at = Date.now()
      if (at - saved < 1_000) return
      saved = at
      try {
        sessionStorage.setItem(KEY, String(at))
      } catch {
        // As above.
      }
    },
    msAgo: () => (at > 0 ? Date.now() - at : undefined),
  }
}

/** Listen for as long as the script lives. Answers what ends it. */
export function registerSnapshots(host: Host): () => void {
  const compose = host.chat?.compose
  // An older console can't be handed files. A browser that a program drives,
  // an agent's say, is nobody's chat.
  if (!compose || navigator.webdriver) return () => {}
  // A worker's page or the traces alone have no chat, and only a new document
  // leads from there to one that has.
  if (ALONE.test(window.location.hash)) return () => {}

  let ended = false
  const use = lastUse()
  if (document.hasFocus()) use.now()

  const taking = new Set<string>()
  /** In a draft already: only the worker doesn't know yet. */
  const placed = new Set<string>()
  const take = async (id: string) => {
    if (ended || taking.has(id)) return
    taking.add(id)
    try {
      if (!placed.has(id)) {
        const files = await claimSnapshot(host.iii, id, use.msAgo())
        if (!files || ended) return askAgain(RELEASED_MS)
        // Without a chat on screen, one opens beside this worker's page.
        if (compose({ files, beside: 'ext:computer' }) === 'unavailable') return askAgain(RELEASED_MS)
        placed.add(id)
      }
      await host.iii.call(SNAPSHOTS_DONE_FUNCTION_ID, { id })
      placed.delete(id)
    } catch (err) {
      console.warn('[computer-ui] a SnapShot did not arrive', err)
      askAgain(RELEASED_MS)
    } finally {
      taking.delete(id)
    }
  }
  const takeWaiting = async () => {
    if (ended) return
    // The worker lists none of these while it waits for their `done`.
    for (const id of [...placed]) await take(id)
    try {
      const { ids } = await host.iii.call<{ ids: string[] }>(SNAPSHOTS_WAITING_FUNCTION_ID, {})
      for (const id of ids) await take(id)
    } catch {
      // An older worker has none.
    }
  }

  // One each: an earlier reason to ask stands beside a later one.
  const timers = new Set<ReturnType<typeof setTimeout>>()
  function askAgain(ms: number) {
    if (ended) return
    const timer = setTimeout(() => {
      timers.delete(timer)
      void takeWaiting()
    }, ms)
    timers.add(timer)
  }

  const onUse = () => use.now()
  const onFocus = () => {
    use.now()
    void takeWaiting()
  }
  window.addEventListener('focus', onFocus)
  window.addEventListener('pointerdown', onUse, { capture: true, passive: true })
  window.addEventListener('keydown', onUse, { capture: true, passive: true })

  const offs: Array<() => void> = []
  try {
    offs.push(
      host.iii.on(HANDLER, (event: unknown) => {
        const id = (event as { id?: unknown } | null)?.id
        if (typeof id === 'string') void take(id)
      }),
      host.iii.observe({ function_id: ON_SNAPSHOT_FUNCTION_ID }, `${HANDLER}::${host.iii.browserId}`),
      // Fires at once with the state as it is, then on each change.
      host.iii.addConnectionStateListener((state) => {
        if (state !== 'connected') return
        askAgain(SETTLED_MS)
        // By then the worker is back too, and has what a page before lost.
        askAgain(RELEASED_MS)
      }),
    )
  } catch (err) {
    console.warn('[computer-ui] SnapShots are not listened for', err)
  }

  return () => {
    ended = true
    for (const timer of timers) clearTimeout(timer)
    window.removeEventListener('focus', onFocus)
    window.removeEventListener('pointerdown', onUse, { capture: true })
    window.removeEventListener('keydown', onUse, { capture: true })
    for (const off of offs) off()
  }
}
