import { Check } from '@iii-workers/icons'
import type { ProviderListEntry } from '@/lib/models-catalog'
import { cn } from '@/lib/utils'
import type { ModelId } from '@/types/chat'
import { ModelMark } from '../ModelMark'
import { providerDisplayName } from '../model-picker-catalog'
import { modelNameFromId, providerForModel } from '../model-picker-presentation'

/**
 * The chat's model while its provider is missing (a restart, a dropped
 * connection): named, checked and marked, so the picker never reads as if
 * the chat had no model. The chat stays on it until someone picks another.
 */
export function UnavailableModel({
  modelId,
  providers,
  phone,
}: {
  modelId: ModelId
  providers: readonly ProviderListEntry[]
  phone?: boolean
}) {
  const providerId = providerForModel(modelId)
  const provider = providers.find(({ id }) => id === providerId)
  const label = providerDisplayName(provider, providerId ?? '—')
  const name = modelNameFromId(modelId)
  return (
    <div
      data-model-unavailable={modelId}
      title={`${name} via ${label}: the provider is not responding. This chat stays on it.`}
      className={cn(
        'flex shrink-0 items-center gap-2.5 rounded-md bg-surface-selected px-2',
        phone ? 'min-h-11 text-base' : 'h-9',
      )}
    >
      <ModelMark
        modelId={modelId}
        modelLabel={name}
        providerIconSvg={provider?.icon_svg}
        providerLabel={label}
        providerId={providerId}
      />
      <span className="min-w-0 truncate">{name}</span>
      <span className="text-ink-faint">{label}</span>
      <span className="ml-auto shrink-0 text-warn">Unavailable</span>
      <Check aria-hidden className="size-4 shrink-0" />
    </div>
  )
}
