import { PartRow } from '@/components/parts/PartRow'
import { chatCalls } from '@/lib/chat-calls'
import { GENERAL_ANCHOR } from '../lib/general-settings-index'

/** How what an agent called is drawn. */
export const ChatCallsRow = () => (
  <PartRow
    kind={chatCalls}
    id={GENERAL_ANCHOR.chatCalls}
    label="Calls"
    description="How what an agent called is drawn, on every device."
  />
)
