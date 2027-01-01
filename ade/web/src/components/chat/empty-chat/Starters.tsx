import { useState } from 'react'
import type { EmptyChatRow } from '@/types/injectable-ui'
import {
  STARTER_PROMPTS,
  StarterPrompts,
  startersHidden,
} from '../StarterPrompts'
import { EmptyChatPart } from './EmptyChatPart'

const ROWS: readonly EmptyChatRow[] = STARTER_PROMPTS.map(({ label }) => ({
  id: label,
  group: 'suggested',
  title: label,
}))

/** What stands below the message box of an empty chat: the starting points. */
export function Starters({
  dormant,
  onPick,
}: {
  dormant: boolean
  onPick: (prompt: string) => void
}) {
  // Put away once, they stay away in every look.
  const [rows, setRows] = useState(() => (startersHidden() ? [] : ROWS))
  return (
    <EmptyChatPart
      place="below"
      dormant={dormant}
      rows={rows}
      onPress={(id) => {
        const starter = STARTER_PROMPTS.find(({ label }) => label === id)
        if (starter) onPick(starter.prompt)
      }}
      own={
        <StarterPrompts
          dormant={dormant}
          onPick={onPick}
          onHide={() => setRows([])}
        />
      }
    />
  )
}
