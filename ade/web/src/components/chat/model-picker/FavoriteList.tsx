import { GripVertical } from '@iii-workers/icons'
import { Reorder, useDragControls, useReducedMotion } from 'motion/react'
import { type KeyboardEvent, type ReactNode, useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { cn } from '@/lib/utils'
import { formatModelLabel } from '../model-picker-presentation'
import type { ModelRowData } from './picker-list'

/** Where an arrow, Home or End moves the row at `at`; null for another key. */
export function stepOf(key: string, at: number, count: number): number | null {
  const to =
    key === 'ArrowUp'
      ? at - 1
      : key === 'ArrowDown'
        ? at + 1
        : key === 'Home'
          ? 0
          : key === 'End'
            ? count - 1
            : null
  return to === null ? null : Math.max(0, Math.min(to, count - 1))
}

function FavoriteItem({
  row,
  onStep,
  children,
}: {
  row: ModelRowData
  onStep: (event: KeyboardEvent) => void
  children: (grip: ReactNode) => ReactNode
}) {
  const controls = useDragControls()
  const still = useReducedMotion() ?? false
  const [dragging, setDragging] = useState(false)
  return (
    <Reorder.Item
      as="div"
      value={row.key}
      dragListener={false}
      dragControls={controls}
      onDragStart={() => setDragging(true)}
      onDragEnd={() => setDragging(false)}
      layout={still ? undefined : true}
      transition={{
        layout: still
          ? { duration: 0 }
          : { duration: 0.18, ease: [0.2, 0, 0, 1] },
      }}
      className={cn(
        'relative rounded-md',
        dragging && 'z-10 bg-panel-raised shadow-raised',
      )}
    >
      {children(
        <Button
          type="button"
          variant="quiet"
          size="icon-xs"
          aria-label={`Move ${formatModelLabel(row.option.label)}`}
          title="Drag, or use the arrow keys"
          onPointerDown={(event) => {
            event.preventDefault()
            controls.start(event)
          }}
          onKeyDown={onStep}
          className="cursor-grab touch-none active:cursor-grabbing"
        >
          <GripVertical aria-hidden className="size-4" />
        </Button>,
      )}
    </Reorder.Item>
  )
}

/** The favorites, each with a grip to drag it or move it by keyboard. */
export function FavoriteList({
  rows,
  onArrange,
  children,
}: {
  rows: ModelRowData[]
  onArrange: (rows: ModelRowData[]) => void
  /** One row, with its grip to put in front. */
  children: (row: ModelRowData, grip: ReactNode) => ReactNode
}) {
  const byKey = new Map(rows.map((row) => [row.key, row]))
  return (
    <Reorder.Group
      as="div"
      axis="y"
      className="flex flex-col gap-0.5"
      values={rows.map((row) => row.key)}
      onReorder={(keys: string[]) =>
        onArrange(keys.flatMap((key) => byKey.get(key) ?? []))
      }
    >
      {rows.map((row, at) => (
        <FavoriteItem
          key={row.key}
          row={row}
          onStep={(event) => {
            const to = stepOf(event.key, at, rows.length)
            if (to === null) return
            event.preventDefault()
            event.stopPropagation()
            if (to === at) return
            const next = rows.filter((other) => other !== row)
            next.splice(to, 0, row)
            onArrange(next)
          }}
        >
          {(grip) => children(row, grip)}
        </FavoriteItem>
      ))}
    </Reorder.Group>
  )
}
