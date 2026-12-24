/** What the windows of one browser say to each other (`lib/chat-windows.ts`). */

import type { UnsavedDraft } from '@/hooks/lib/draft-handover'

export type ChatWindowMessage =
  /** Which chats are in windows of their own? */
  | { type: 'who' }
  | { type: 'start' | 'here'; id: string; from: string }
  | { type: 'gone'; id: string; from: string; unsaved?: UnsavedDraft }
  /** To the window that has the chat: words to add, or a draft to read again. */
  | { type: 'handed-over'; id: string; unsaved?: UnsavedDraft }
  /** `at`: when it was asked, for a window that hears it much later. */
  | { type: 'give-back'; id: string; at: number }
  | { type: 'giving-back'; id: string }
  /** No answer: the chat is shown elsewhere now. */
  | { type: 'taken'; id: string }
  /** The words of a window that heard so too late to save them. */
  | { type: 'late'; to: string; id: string; unsaved?: UnsavedDraft }
  | { type: 'kept'; id: string; from: string; reason: string }
  | { type: 'who-is-main'; from: string }
  | { type: 'main'; to: string; from: string; focusedAt: number }
  /** `target` is checked by whoever shows it (`parseTarget`). */
  | { type: 'show'; to: string; target: unknown }
