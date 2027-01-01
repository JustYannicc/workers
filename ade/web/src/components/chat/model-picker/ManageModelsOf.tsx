import type { ModelPickerContentProps } from './lib/picker-props'
import { placeOfStar } from './lib/star-place'
import type { PickerLook } from './looks/look'

/** The window with every model of one harness, whichever look opened it. */
export function ManageModelsOf({
  instanceId: opened,
  Manage,
  onClose,
  ...picker
}: Pick<
  ModelPickerContentProps,
  | 'activeInstanceId'
  | 'instanceEntries'
  | 'modelOptionsByInstance'
  | 'favorites'
  | 'onToggleFavorite'
  | 'onMoveFavorite'
  | 'onAddProvider'
> & {
  /** The harness that is looked at. */
  instanceId: string | null
  Manage: PickerLook['Manage']
  onClose: () => void
}) {
  const managed =
    picker.instanceEntries.find(({ instanceId }) => instanceId === opened) ??
    picker.instanceEntries.find(
      ({ instanceId }) => instanceId === picker.activeInstanceId,
    )
  if (!Manage || !managed) return null
  const { instanceId } = managed
  const offered = (picker.modelOptionsByInstance.get(instanceId) ?? []).filter(
    (one) => !one.isFixed,
  )
  return (
    <Manage
      onClose={onClose}
      harness={managed.displayName}
      models={offered}
      starred={picker.favorites.flatMap((star) => {
        const its = offered.find(({ slug }) => slug === star.model)
        return its && star.instanceId === instanceId
          ? [{ model: its, startsAt: star.startsAt }]
          : []
      })}
      onToggle={(slug) => picker.onToggleFavorite(instanceId, slug)}
      onPlace={(slug, to) =>
        picker.onMoveFavorite?.(
          instanceId,
          slug,
          placeOfStar(
            picker.favorites,
            instanceId,
            new Set(offered.map((one) => one.slug)),
            to,
          ),
        )
      }
      onAddProvider={picker.onAddProvider}
    />
  )
}
