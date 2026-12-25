import { ChevronDown } from '@iii-workers/icons'
import { Button } from '@/components/shadcn/button'
import { cn } from '@/lib/utils'
import type { HiddenSteps } from './detail-level'

/** The one line a turn keeps for the steps the detail level hides, and the way
 *  to them and back. */
export function HiddenStepsRow({
  steps,
  worked,
  onToggle,
}: {
  steps: HiddenSteps
  /** How long the turn took, when the batch that would say so is hidden. */
  worked: string | null
  onToggle: () => void
}) {
  const noun = steps.count === 1 ? 'step' : 'steps'
  return (
    <div className="flex items-center gap-2">
      <Button
        type="button"
        variant="quiet"
        aria-expanded={steps.open}
        onClick={onToggle}
        data-hidden-steps={steps.count}
        className="-ml-3"
      >
        {steps.open
          ? `Hide ${steps.count} ${noun}`
          : `Show ${steps.count} hidden ${noun}`}
        <ChevronDown aria-hidden className={cn(steps.open && 'rotate-180')} />
      </Button>
      {worked ? (
        <span className="chat-tool-group__worked" data-turn-worked="">
          {worked}
        </span>
      ) : null}
    </div>
  )
}
