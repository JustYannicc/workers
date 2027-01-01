import { PartSelect } from '@/components/parts/PartSelect'
import { usePart } from '@/hooks/use-part-choices'
import {
  choosePickerLook,
  hasWorkerPickers,
  pickerLooks,
  usePickerLook,
} from '@/lib/model-picker-look'
import { cn } from '@/lib/utils'
import { LOOKS } from './looks'

/** At the end of the picker's last line: how it looks, changed at once. */
export function LookChoice() {
  const look = usePickerLook()
  const view = usePart(pickerLooks)
  const { notStored } = view
  return (
    <fieldset
      aria-label="Style of this picker"
      className="ml-auto flex h-7 shrink-0 items-center gap-2.5 px-2 text-xs text-ink-faint"
    >
      {notStored ? (
        <span role="alert">Not saved on the engine</span>
      ) : (
        <span aria-hidden>Style</span>
      )}
      {hasWorkerPickers(view) ? (
        <PartSelect
          kind={pickerLooks}
          label="Style of this picker"
          size="sm"
          className="max-w-56"
        />
      ) : (
        LOOKS.map(({ id, title, description }) => (
          <label
            key={id}
            title={description}
            className={cn(
              'cursor-pointer rounded-sm has-focus-visible:outline-2 has-focus-visible:outline-ring has-focus-visible:outline-offset-2',
              id === look ? 'font-medium text-ink' : 'hover:text-ink',
            )}
          >
            <input
              type="radio"
              name="look-of-this-picker"
              value={id}
              checked={id === look}
              onChange={() => choosePickerLook(id)}
              className="sr-only"
            />
            {title}
          </label>
        ))
      )}
    </fieldset>
  )
}
