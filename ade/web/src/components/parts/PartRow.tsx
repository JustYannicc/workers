import { usePart } from '@/hooks/use-part-choices'
import { hasPartRow, type PartKind } from '@/lib/parts/part-kind'
import { SettingsRow } from '@/pages/Configuration/components/primitives'
import { PartSelect } from './PartSelect'

/** Which look a part has. Hidden while there is nothing to choose. */
export function PartRow({
  kind,
  id,
  label,
  description,
}: {
  kind: PartKind
  id: string
  label: string
  description: string
}) {
  const view = usePart(kind)
  if (!hasPartRow(view)) return null
  const current = view.offers.find((offer) => offer.key === view.wanted)
  return (
    <SettingsRow
      id={id}
      label={label}
      description={
        view.notStored ? (
          <span role="alert">
            Couldn’t save it on the engine. It stays this way in this browser.
          </span>
        ) : (
          [current?.description, current?.path && `From ${current.path}.`]
            .filter(Boolean)
            .join(' ') || description
        )
      }
      control={<PartSelect kind={kind} label={label} className="min-w-40" />}
    />
  )
}
