import { Button } from '@/components/shadcn/button'
import { pickerLooks } from '@/lib/model-picker-look'

/** Why the console's own look is drawn and not the worker's one chose. */
export function StandInLine({
  why,
  retry,
}: {
  why: string
  retry?: (() => void) | undefined
}) {
  return (
    <div
      role="status"
      className="flex shrink-0 flex-wrap items-center gap-1 border-t border-edge px-3 py-1.5 text-xs text-ink-faint"
    >
      <span className="wrap-anywhere">{why} This is the ADE's own.</span>
      {retry ? (
        <Button type="button" variant="quiet" size="xs" onClick={retry}>
          Try again
        </Button>
      ) : null}
      <Button
        type="button"
        variant="quiet"
        size="xs"
        onClick={() => pickerLooks.choose(pickerLooks.standIn)}
      >
        Keep this one
      </Button>
    </div>
  )
}
