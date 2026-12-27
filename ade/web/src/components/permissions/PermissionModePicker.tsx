import { Settings2, ShieldQuestion } from '@iii-workers/icons'
import { useLayoutEffect, useRef, useState } from 'react'
import { IconButton } from '@/components/ui/IconButton'
import { LockedModelLabel } from '@/components/ui/LockedModelLabel'
import { Select } from '@/components/ui/Select'
import { SheetOptionList } from '@/components/ui/SheetNavigation'
import type { PermissionMode } from '@/lib/backend/approval-settings'
import { cn } from '@/lib/utils'
import { GENERAL_ANCHOR } from '@/pages/Configuration/lib/general-settings-index'
import { openGeneralSettingsRow } from '@/pages/Configuration/lib/reveal-general-row'
import { FullModeConfirmDialog } from './FullModeConfirmDialog'
import { PERMISSION_MODE_ICONS } from './PermissionButton'

export const MODES: Array<{
  value: PermissionMode
  label: string
  description: string
}> = [
  {
    value: 'manual',
    label: 'Manual',
    description: 'Asks before each function.',
  },
  {
    value: 'auto',
    label: 'Auto',
    description: 'Allowed functions run, the rest ask.',
  },
  {
    value: 'full',
    label: 'Full',
    description: 'Every function runs, no prompts.',
  },
]

/** Why the mode is shown without a choice; `reason` is approval-gate's own. */
function lockedHint(reason: string): string {
  return `This console may not change the permission mode. ${reason}`
}

interface PermissionModePickerProps {
  /** Backend-owned mode for THIS conversation. */
  value: PermissionMode
  /** Sets mode for THIS conversation; selecting full goes through a confirm. */
  onChange: (next: PermissionMode) => void
  disabled?: boolean
  /** `value` is not known yet: says so, names no mode, and takes no pick. */
  loading?: boolean
  /** Why this console may not change it, when it may not. */
  lockedReason?: string | null
  /** The reason is being read: ask whether it still holds. */
  onReadAgain?: () => void
}

/**
 * In-chat permission mode picker. Lives next to the composer as one compact
 * dropdown and commits each change directly to the backend through `onChange`.
 * Selecting Full gates on the shared confirmation dialog. Allowlist
 * management lives in global Settings, so keep this control narrow.
 */
export function PermissionModePicker({
  value,
  onChange,
  disabled: locked,
  loading = false,
  lockedReason,
  onReadAgain,
}: PermissionModePickerProps) {
  const disabled = locked || loading
  const [pendingFull, setPendingFull] = useState(false)
  // Alone in a narrow composer, it has to tell the modes apart.
  const ModeIcon = loading ? ShieldQuestion : PERMISSION_MODE_ICONS[value]

  // The lock and the picker take each other's place, also under the keyboard.
  const boxRef = useRef<HTMLSpanElement>(null)
  const focusedRef = useRef(false)
  // Not while the mode is unknown: the lock names it.
  const isLocked = Boolean(lockedReason) && !loading
  useLayoutEffect(() => {
    // Asked before the lock came, the question doesn't come back after it.
    if (isLocked) setPendingFull(false)
    if (focusedRef.current && document.activeElement === document.body)
      boxRef.current?.querySelector('button')?.focus()
  }, [isLocked])
  const box = {
    ref: boxRef,
    onFocus: () => {
      focusedRef.current = true
    },
    onBlur: () => {
      focusedRef.current = false
    },
    // One pill like the model and agent beside it: icon, label, chevron,
    // quiet until hovered. Auto carries a gear to the allowlist that decides
    // what it runs.
    className: 'inline-flex min-w-0 shrink-0 items-center',
    // Manual is its icon alone.
    title: `Permissions: ${loading ? 'loading' : (MODES.find((mode) => mode.value === value)?.label ?? value)}`,
  }

  if (lockedReason && isLocked)
    return (
      <span {...box}>
        <LockedModelLabel
          name="approval mode"
          icon={ModeIcon}
          label={MODES.find((mode) => mode.value === value)?.label ?? value}
          hint={lockedHint(lockedReason)}
          onOpen={onReadAgain}
        />
      </span>
    )

  function handleSelect(next: PermissionMode) {
    if (disabled || next === value) return
    if (next === 'full') {
      setPendingFull(true)
      return
    }
    onChange(next)
  }

  return (
    <>
      <span {...box}>
        <Select<PermissionMode>
          value={value}
          onChange={handleSelect}
          disabled={disabled}
          aria-label="approval mode"
          leading={
            <ModeIcon
              className={cn('size-4', value === 'full' && 'text-warn')}
            />
          }
          appearance="pill"
          popupClassName="min-w-64"
          options={loading ? [{ value, label: 'Loading' }] : MODES}
        />
        {value === 'auto' && !loading ? (
          <IconButton
            label="Configure the Auto mode allowlist"
            data-auto-allowlist
            disabled={disabled}
            onClick={() =>
              openGeneralSettingsRow([
                GENERAL_ANCHOR.allowlist,
                GENERAL_ANCHOR.permissions,
              ])
            }
          >
            <Settings2 aria-hidden className="size-4" />
          </IconButton>
        ) : null}
      </span>
      <FullModeConfirmDialog
        open={pendingFull}
        onOpenChange={setPendingFull}
        onConfirm={() => onChange('full')}
        scope="conversation"
      />
    </>
  )
}

interface PermissionModePickerPanelProps {
  /** `null`: not known yet, so none is shown as chosen. */
  value: PermissionMode | null
  onChange: (next: PermissionMode) => void
  /** A tap on the mode that holds already. */
  onReselect?: () => void
  onRequestFull: () => void
  disabled?: boolean
  lockedReason?: string | null
  className?: string
}

/** Inline permission choices for an existing navigable sheet. */
export function PermissionModePickerPanel({
  value,
  onChange,
  onReselect,
  onRequestFull,
  disabled,
  lockedReason,
  className,
}: PermissionModePickerPanelProps) {
  return (
    <>
      {lockedReason ? (
        <p className="mb-3 px-1 text-sm text-ink-faint">
          {lockedHint(lockedReason)}
        </p>
      ) : null}
      <SheetOptionList
        value={value}
        disabled={disabled || !!lockedReason}
        className={className}
        onReselect={onReselect}
        onChange={(next) => {
          if (next === 'full') onRequestFull()
          else onChange(next)
        }}
        options={MODES}
      />
    </>
  )
}
