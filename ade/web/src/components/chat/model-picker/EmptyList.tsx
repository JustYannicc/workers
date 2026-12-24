import type { ReactNode } from 'react'
import { Button } from '@/components/shadcn/button'
import { Pressable } from '@/components/ui/Pressable'
import { HarnessMark } from '../HarnessMark'
import type { HarnessList } from './picker-list'

/**
 * In place of the rows: that nothing matches or is starred, why a harness has
 * no models, or the harness itself when it chooses its own.
 */
export function EmptyList({
  list,
  bare,
  disabled,
  onPickHarness,
  onManageHarnesses,
  children,
}: {
  /** The harness whose tab is empty; undefined for a search or the favorites. */
  list: HarnessList | undefined
  /** The chat can go there without choosing a model. */
  bare: boolean
  disabled?: boolean
  onPickHarness: (harness: string) => void
  onManageHarnesses?: () => void
  /** What to say when there is nothing to pick. */
  children: ReactNode
}) {
  if (list && bare) {
    return (
      <Pressable
        data-harness-row={list.harness.id}
        disabled={disabled}
        onClick={() => onPickHarness(list.harness.id)}
        className="flex min-h-9 w-full shrink-0 items-center gap-2.5 rounded-md px-2 text-left hover:bg-surface-hover"
      >
        <HarnessMark harness={list.harness} />
        <span className="min-w-0 flex-1 truncate">Use {list.harness.name}</span>
        <span className="text-ink-faint">Its own model</span>
      </Pressable>
    )
  }
  return (
    <div className="px-2 py-3 text-ink-faint">
      {children}
      {list && list.harness.state !== 'ready' ? (
        <Button
          type="button"
          variant="secondary"
          size="sm"
          onClick={onManageHarnesses}
          className="mt-3 flex"
        >
          Harness settings
        </Button>
      ) : null}
    </div>
  )
}
