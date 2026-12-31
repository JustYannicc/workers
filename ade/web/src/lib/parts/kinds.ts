import '@/components/chat/message-look/own-looks'
import '@/components/chat-parts/own-list'
import { chatFrames } from '@/lib/chat-frame'
import { chatLists } from '@/lib/chat-parts'
import { messageLooks } from '@/lib/message-looks'
import type { PartKind } from './part-kind'

/** Every part of the console that comes in more than one look, with the looks
 *  the console itself offers. */
export const partKinds: readonly PartKind[] = [
  chatLists,
  chatFrames,
  messageLooks,
]
