import { readPromptClipboard } from '@/lib/attachments/prompt-clipboard'
import { chatFromLink } from '@/lib/chat-link'

/**
 * The chat a paste names, when it is one link to a chat and nothing else: files
 * copied with it would be lost. A link to a message stays a link, as a mention
 * names only the whole chat.
 */
export function pastedChat(data: DataTransfer | null): string | null {
  const link = data?.getData('text/plain').trim() ?? ''
  if (/\s/.test(link)) return null
  const chat = chatFromLink(link)
  if (!chat || chat.entryId) return null
  return data?.files.length || readPromptClipboard(data) ? null : chat.sessionId
}
