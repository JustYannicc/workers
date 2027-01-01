import { PartRow } from '@/components/parts/PartRow'
import { emptyChats } from '@/lib/empty-chat'
import { GENERAL_ANCHOR } from '../lib/general-settings-index'

/** What a new chat shows. */
export const EmptyChatRow = () => (
  <PartRow
    kind={emptyChats}
    id={GENERAL_ANCHOR.emptyChat}
    label="Empty chat"
    description="What a new chat shows, on every device."
  />
)
