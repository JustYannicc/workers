import { Check } from '@iii-workers/icons'
import type { ReactNode } from 'react'
import { Kbd } from '@/components/ui/Kbd'
import { Pressable } from '@/components/ui/Pressable'
import type { ProviderAccount } from '@/lib/provider-accounts'
import { connectionKindOf } from '@/lib/provider-connection'
import { cn } from '@/lib/utils'
import { FavoriteStar } from '../FavoriteStar'
import { HarnessMark } from '../HarnessMark'
import { ModelIdentityMeta, modelIdentityTitle } from '../ModelIdentity'
import { ModelMark } from '../ModelMark'
import { providerDisplayName } from '../model-picker-catalog'
import {
  formatModelLabel,
  providerForModel,
} from '../model-picker-presentation'
import type { ModelRowData } from './picker-list'

export interface ModelRowProps {
  row: ModelRowData
  /** Marked by its harness (favorites, search), else by the model's maker. */
  byHarness: boolean
  /** The same model comes from two providers: say which. */
  showProvider: boolean
  account: ProviderAccount | null
  selected: boolean
  active: boolean
  starred: boolean
  /** Why it can't be picked; the row stays legible and can be starred. */
  reason: string | null
  disabled?: boolean
  touch?: boolean
  /** The effort a favorite applies, in words. */
  effortLabel?: string
  /** The chord that picks it, as key caps. */
  hint?: string
  /** Before the button: a favorite's grip. */
  leading?: ReactNode
  onPick: () => void
  onActive: () => void
  onStar: () => void
}

/** One model: its button, and beside it the star, which never picks it. */
export function ModelRow({
  row,
  byHarness,
  showProvider,
  account,
  selected,
  active,
  starred,
  reason,
  disabled,
  touch,
  effortLabel,
  hint,
  leading,
  onPick,
  onActive,
  onStar,
}: ModelRowProps) {
  const label = formatModelLabel(row.option.label)
  const providerId = providerForModel(row.option.id)
  const providerLabel = providerDisplayName(row.provider, providerId ?? '—')
  const title = modelIdentityTitle({
    modelLabel: label,
    providerLabel,
    kind: connectionKindOf(providerId, row.provider, account),
    account,
  })
  return (
    <div
      className={cn(
        'group/model-row flex min-w-0 shrink-0 items-center rounded-md pr-1 transition-colors duration-100',
        // The hovered row takes the hover wash, the chosen one the selected
        // fill, one step darker under the pointer: never two selections.
        selected
          ? active
            ? 'bg-surface-active'
            : 'bg-surface-selected'
          : active && 'bg-surface-hover',
      )}
    >
      {leading}
      <Pressable
        id={`model-option-${row.key}`}
        data-model-option={row.option.id}
        data-model-row={row.key}
        disabled={disabled || reason !== null}
        aria-pressed={selected}
        aria-description={reason ?? undefined}
        title={reason ? `${title}. ${reason}` : title}
        onClick={onPick}
        onMouseEnter={onActive}
        className={cn(
          'flex min-w-0 flex-1 items-center rounded-md text-left disabled:opacity-40',
          touch ? 'min-h-11 gap-3 px-2 text-base' : 'h-9 gap-2.5 text-sm',
          !touch && (leading ? 'pr-2' : 'px-2'),
        )}
      >
        {byHarness ? (
          <HarnessMark harness={row.harness} />
        ) : (
          <ModelMark
            modelId={row.option.id}
            modelLabel={row.option.label}
            providerIconSvg={row.provider?.icon_svg}
            providerLabel={providerLabel}
            providerId={providerId}
          />
        )}
        <span className="min-w-0 truncate">
          {label}
          {byHarness ? (
            <span className="sr-only">, {row.harness.name}</span>
          ) : null}
        </span>
        {showProvider ? (
          <ModelIdentityMeta
            providerId={providerId}
            providerLabel={providerLabel}
            provider={row.provider}
            account={account}
            accountStyle="dot"
          />
        ) : null}
        <span className="ml-auto flex shrink-0 items-center gap-2">
          {effortLabel ? (
            <span className="text-ink-faint">{effortLabel}</span>
          ) : null}
          {selected ? <Check aria-hidden className="size-4 text-ink" /> : null}
          {hint ? <Kbd aria-hidden>{hint}</Kbd> : null}
        </span>
      </Pressable>
      <FavoriteStar
        label={label}
        starred={starred}
        active={active}
        touch={touch}
        disabled={disabled}
        onToggle={onStar}
      />
    </div>
  )
}
