/**
 * Messages on their way out of this page, by chat: from the press of Send until
 * the send is through. No status says so before the harness has the message,
 * and until then it can still upload files, in the folder the chat had.
 */
const sending = new Map<string, number>()

export function isSending(chatId: string): boolean {
  return sending.has(chatId)
}

/** Mark the chat while `send` runs. */
export async function whileSending<T>(
  chatId: string,
  send: () => Promise<T>,
): Promise<T> {
  sending.set(chatId, (sending.get(chatId) ?? 0) + 1)
  try {
    return await send()
  } finally {
    const left = (sending.get(chatId) ?? 1) - 1
    if (left > 0) sending.set(chatId, left)
    else sending.delete(chatId)
  }
}
