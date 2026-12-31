import { PartRow } from '@/components/parts/PartRow'
import { chatFrames } from '@/lib/chat-frame'
import { GENERAL_ANCHOR } from '../lib/general-settings-index'

/** How a chat and its side panel stand. */
export const ChatFrameRow = () => (
  <PartRow
    kind={chatFrames}
    id={GENERAL_ANCHOR.chatFrame}
    label="Chat layout"
    description="How a chat and its side panel stand, on every device."
  />
)
