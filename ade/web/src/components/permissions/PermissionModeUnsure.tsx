import { Button } from '@/components/ui/Button'
import { StatusPanel } from '@/components/ui/StatusPanel'
import type { PermissionMode } from '@/lib/backend/approval-settings'
import { MODES } from './PermissionModePicker'

const labelOf = (mode: PermissionMode) =>
  MODES.find(({ value }) => value === mode)?.label ?? mode

/**
 * A change of the permission mode got no answer, so the mode on screen may not
 * be the one that holds for long. Picking the one that shows already changes
 * nothing, so it is set from here.
 */
export function PermissionModeUnsure({
  asked,
  shown,
  onKeep,
  onDismiss,
}: {
  asked: PermissionMode
  shown: PermissionMode
  onKeep: () => void
  onDismiss: () => void
}) {
  return (
    <StatusPanel
      role="alert"
      variant="alert"
      className="mb-2"
      headline={`Permission mode may still change to ${labelOf(asked)}`}
      detail="approval-gate has not answered yet. The mode shown is checked again for a few minutes."
      action={
        <span className="flex gap-2">
          <Button variant="ghost" size="sm" onClick={onKeep}>
            Set {labelOf(shown)}
          </Button>
          <Button variant="ghost" size="sm" onClick={onDismiss}>
            Dismiss
          </Button>
        </span>
      }
    />
  )
}
