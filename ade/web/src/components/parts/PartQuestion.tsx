import { useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { usePart } from '@/hooks/use-part-choices'
import { useAppearance } from '@/lib/appearance-prefs'
import { listedParts } from '@/lib/parts/listed'
import type { PartKind, PartOffer } from '@/lib/parts/part-kind'
import { cn } from '@/lib/utils'

// viewport: phone chrome — the note is fixed to the window, so the window's width
// says whether the menu bar has the one about an agent's look.

/** It may come up under the pointer: a press this early meant something else. */
const TOO_EARLY_MS = 500

/**
 * A worker's look that was chosen somewhere else. The console's own is drawn
 * until the person says so here, and one question stands here at a time. It
 * floats below the chat's header, whatever is open: a phone with a chat open
 * has no list to put it under.
 */
export function PartQuestion({ kinds }: { kinds: readonly PartKind[] }) {
  const [first, ...rest] = kinds
  const question = usePart(first).question
  if (!question)
    return rest.length > 0 ? (
      <PartQuestion key={rest[0].entry} kinds={rest} />
    ) : null
  return (
    <Asks
      key={`${first.entry} ${question.key} ${question.revision}`}
      question={question}
      part={listedParts.find(({ id }) => id === first.entry)?.name}
      onAnswer={first.answer}
    />
  )
}

function Asks({
  question,
  part,
  onAnswer,
}: {
  question: PartOffer
  /** What it is a look of: the note stands away from that part. */
  part?: string
  onAnswer: (yes: boolean) => void
}) {
  const [since] = useState(() => performance.now())
  const [{ agentLook }] = useAppearance()
  const answer = (yes: boolean) => {
    if (performance.now() - since >= TOO_EARLY_MS) onAnswer(yes)
  }
  return (
    <div
      role="status"
      className={cn(
        'fixed inset-x-4 z-40 mx-auto flex max-w-sm flex-col gap-2 rounded-lg bg-popover px-4 py-3 font-sans text-sm text-popover-foreground shadow-md ring-1 ring-popover-edge',
        // The note about an agent's look stands there where the bar has no room.
        agentLook ? 'top-48 xl:top-30' : 'top-30',
      )}
    >
      <span className="wrap-anywhere">
        Another device or program chose {question.title}
        {part ? ` for ${part}` : null} ({question.path}). Use it here too?
      </span>
      <span className="flex gap-1">
        <Button variant="secondary" size="sm" onClick={() => answer(true)}>
          Use it
        </Button>
        <Button variant="ghost" size="sm" onClick={() => answer(false)}>
          No
        </Button>
      </span>
    </div>
  )
}
