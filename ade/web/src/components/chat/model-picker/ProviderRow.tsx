import { ChevronRight } from '@iii-workers/icons'
import { Button } from '@/components/shadcn/button'
import { Pressable } from '@/components/ui/Pressable'
import type { ProviderListEntry } from '@/lib/models-catalog'
import { providerDisplayName } from '../model-picker-catalog'
import { ProviderIcon } from '../ProviderIcon'
import { XaiDiscoveryStatus } from '../XaiDiscoveryStatus'
import type { PickerRow } from './picker-list'

/** Between the models: a provider's heading, its notice, or how to set it up. */
export function ProviderRow({
  row,
  provider,
  disabled,
  onConfigure,
  onRetryXai,
}: {
  row: Extract<PickerRow, { kind: 'provider' | 'notice' | 'setup' }>
  provider: ProviderListEntry | undefined
  disabled?: boolean
  onConfigure?: (providerId: string) => void
  onRetryXai?: () => Promise<void>
}) {
  const id = row.group.label
  const label = providerDisplayName(provider, id)
  if (row.kind === 'notice') {
    return provider?.discovery ? (
      <XaiDiscoveryStatus
        status={provider.discovery}
        onRetry={onRetryXai}
        unavailable={provider.available === false}
      />
    ) : null
  }
  if (row.kind === 'provider') {
    return (
      <div
        data-provider-group={id}
        className="flex h-8 shrink-0 items-center justify-between gap-3 px-2"
      >
        <h3 className="flex min-w-0 items-center gap-2 text-xs font-medium text-ink-faint">
          <ProviderIcon
            iconSvg={provider?.icon_svg}
            label={label}
            providerId={id}
          />
          <span className="min-w-0 truncate">{label}</span>
        </h3>
        {row.configured ? (
          <Button
            type="button"
            variant="quiet"
            size="xs"
            disabled={disabled}
            onClick={() => onConfigure?.(id)}
            className="-mr-2"
          >
            Configure
          </Button>
        ) : null}
      </div>
    )
  }
  return row.note ? (
    <p className="px-2 py-2 text-ink-faint">{row.note}</p>
  ) : (
    <Pressable
      data-configure-provider={id}
      disabled={disabled}
      onClick={() => onConfigure?.(id)}
      className="flex min-h-9 w-full shrink-0 items-center gap-3 rounded-md px-2 text-left hover:bg-surface-hover"
    >
      <span className="min-w-0 flex-1 truncate">Configure {label}</span>
      <ChevronRight aria-hidden className="size-4 text-ink-faint" />
    </Pressable>
  )
}
