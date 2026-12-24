/**
 * Messages on their way out, per chat: out of the composer, and neither with
 * the harness nor back in the draft. While one is, its words are nowhere else,
 * so a window that lets go of the chat waits for it.
 */

const underWay = new Map<string, Set<symbol>>()
const waiting = new Map<string, Set<() => void>>()

/** One more message left the composer; call the answer once it has arrived somewhere. */
export function beginChatSend(chatId: string): () => void {
  const send = Symbol(chatId)
  const sends = underWay.get(chatId) ?? new Set()
  underWay.set(chatId, sends.add(send))
  return () => {
    if (!sends.delete(send) || sends.size > 0) return
    underWay.delete(chatId)
    for (const wake of waiting.get(chatId) ?? []) wake()
  }
}

/** Resolves to `true` once nothing is under way, `false` after `ms`. */
export async function chatSendsSettled(
  chatId: string,
  ms: number,
): Promise<boolean> {
  if (!underWay.has(chatId)) return true
  let timer: ReturnType<typeof setTimeout> | undefined
  const late = new Promise<false>((resolve) => {
    timer = setTimeout(() => resolve(false), ms)
  })
  const settled = async (): Promise<true> => {
    // One can set off the next (an edit that goes out after its original).
    while (underWay.has(chatId)) {
      await new Promise<void>((resolve) => {
        const wakes = waiting.get(chatId) ?? new Set()
        const wake = () => {
          wakes.delete(wake)
          resolve()
        }
        waiting.set(chatId, wakes.add(wake))
      })
    }
    return true
  }
  try {
    return await Promise.race([settled(), late])
  } finally {
    clearTimeout(timer)
  }
}
