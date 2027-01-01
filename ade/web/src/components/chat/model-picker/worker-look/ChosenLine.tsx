import { type ReactNode, useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { DockedPickerContext } from '../docked-context'
import type { ColumnControl } from '../effort-controls'
import { LookChoice } from '../LookChoice'
import { CLASSIC } from '../looks/classic'
import type { TraitsSelection } from '../traits'

/**
 * Under a worker's look, drawn by the console: what is really chosen, the
 * options the look doesn't get, and the way to another look.
 */
export function ChosenLine({
  words,
  others,
  traits,
  disabled,
  children,
}: {
  words: ReadonlyArray<string | null | undefined | false>
  others: ReadonlyArray<ColumnControl>
  traits: TraitsSelection
  disabled: boolean
  /** Who serves the model. */
  children: ReactNode
}) {
  const [isOpen, setIsOpen] = useState(false)
  const { Options } = CLASSIC.look
  return (
    <div
      data-chosen-line
      className="relative z-10 shrink-0 border-t border-edge"
    >
      {isOpen && others.length > 0 ? (
        <DockedPickerContext value={{ modelLabel: '', disabled }}>
          <fieldset
            disabled={disabled}
            aria-label="Other options"
            className="max-h-48 overflow-y-auto border-b border-edge px-3 pb-2"
          >
            {/* One by one: each takes Tab. */}
            {others.map((control) => (
              <Options
                key={control.descriptor.id}
                controls={[control]}
                traits={traits}
                tabStop
                underLevels={false}
              />
            ))}
          </fieldset>
        </DockedPickerContext>
      ) : null}
      <div className="flex min-h-9 flex-wrap items-center gap-x-1 px-3 py-1 text-xs [&_[data-model-details-trigger]_.truncate]:sr-only">
        <output className="min-w-0 py-1 wrap-anywhere text-ink">
          {words.filter(Boolean).join(' · ')}
        </output>
        {children}
        {others.length > 0 ? (
          <Button
            type="button"
            variant="quiet"
            size="xs"
            aria-expanded={isOpen}
            onClick={() => setIsOpen((open) => !open)}
          >
            Other options
          </Button>
        ) : null}
        <LookChoice />
      </div>
    </div>
  )
}
