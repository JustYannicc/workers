import { PartRow } from '@/components/parts/PartRow'
import { messageLooks } from '@/lib/message-looks'
import { GENERAL_ANCHOR } from '../lib/general-settings-index'

/** How messages are drawn. */
export const MessageLookRow = () => (
  <PartRow
    kind={messageLooks}
    id={GENERAL_ANCHOR.chatMessage}
    label="Messages"
    description="How messages are drawn, on every device."
  />
)
