import type { ReactNode } from 'react'
import { cn } from '@/lib/utils'
import type { ReasoningEffortOption, ThinkingLevel } from '@/types/chat'
import { ReasoningEffortSlider } from '../ReasoningEffortSlider'
import { CHECKING } from './EffortColumn'

/** The effort on a phone: a slider under the list, where a thumb reaches it. */
export function EffortFooter({
  options,
  value,
  hasModel,
  onChange,
  checking,
  disabled,
  children,
}: {
  options: ReasoningEffortOption[]
  value: ThinkingLevel
  hasModel: boolean
  onChange: (next: ThinkingLevel) => void
  /** The picked model is being checked; its levels come next. */
  checking?: boolean
  disabled?: boolean
  /** Under it: the speed switch. */
  children?: ReactNode
}) {
  return (
    <div className="relative shrink-0 border-t border-edge px-3 py-3">
      {checking ? (
        <p
          role="status"
          className="absolute inset-0 flex items-center px-3 text-ink-faint"
        >
          {CHECKING}
        </p>
      ) : null}
      {/* Hidden in its place: a footer that got lower would scroll the picked
          row out of sight. */}
      <div className={cn(checking && 'invisible')}>
        {options.length > 1 ? (
          <ReasoningEffortSlider
            options={options}
            value={value}
            onChange={onChange}
            disabled={disabled}
          />
        ) : (
          <p className="flex min-h-6 justify-between gap-3 text-ink-faint">
            <span>Reasoning effort</span>
            <span>
              {hasModel ? 'Fixed for this model' : 'Choose a model to adjust'}
            </span>
          </p>
        )}
        {children}
      </div>
    </div>
  )
}
