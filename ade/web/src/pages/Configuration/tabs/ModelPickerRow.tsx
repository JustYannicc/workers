import { LOOKS } from '@/components/chat/model-picker/looks'
import { PartRow } from '@/components/parts/PartRow'
import { usePart } from '@/hooks/use-part-choices'
import {
  choosePickerLook,
  hasWorkerPickers,
  pickerLooks,
  usePickerLook,
} from '@/lib/model-picker-look'
import { cn } from '@/lib/utils'
import { SettingsRow } from '../components/primitives'
import { GENERAL_ANCHOR } from '../lib/general-settings-index'

/** How the model picker looks, each with a small picture. */
export function ModelPickerRow() {
  const look = usePickerLook()
  const view = usePart(pickerLooks)
  const { notStored } = view
  // Workers bring any number of them, with names of any length.
  if (hasWorkerPickers(view))
    return (
      <PartRow
        kind={pickerLooks}
        id={GENERAL_ANCHOR.modelPicker}
        label="Model picker"
        description="How the model picker looks"
      />
    )
  return (
    <SettingsRow
      id={GENERAL_ANCHOR.modelPicker}
      label="Model picker"
      description={
        notStored ? (
          <span role="alert">
            Couldn’t save it on the engine. It stays this way in this browser.
          </span>
        ) : (
          LOOKS.find(({ id }) => id === look)?.description
        )
      }
      control={
        <fieldset aria-label="Model picker" className="flex gap-4">
          {LOOKS.map(({ id, title, Preview }) => (
            <label
              key={id}
              className={cn(
                'group flex cursor-pointer flex-col items-center gap-1.5 rounded-sm text-sm has-focus-visible:outline-2 has-focus-visible:outline-ring has-focus-visible:outline-offset-4',
                id === look
                  ? 'font-medium text-ink'
                  : 'text-ink-faint hover:text-ink',
              )}
            >
              <input
                type="radio"
                name="model-picker-look"
                value={id}
                checked={id === look}
                onChange={() => choosePickerLook(id)}
                className="sr-only"
              />
              <Preview />
              {title}
            </label>
          ))}
        </fieldset>
      }
    />
  )
}
