// Each of these makes a part of the console and offers the console's own looks
// of it, before any worker's script runs.
import '@/components/chat/empty-chat/own-looks'
import '@/components/chat/message-look/own-looks'
import '@/components/chat-parts/own-list'
import '@/lib/chat-frame'
import '@/lib/model-picker-look'
import '@/lib/theme/colors'
import { startStyles } from '@/lib/style/style-kind'
import { listedParts } from './listed'
import { madeKinds, type PartKind } from './part-kind'

/** Every part in `parts.json`, in that order. */
export const partKinds: readonly PartKind[] = listedParts.flatMap(
  ({ id }) => madeKinds.get(id) ?? [],
)
startStyles(partKinds)
