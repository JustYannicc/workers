'use client'

import {
  ScrollAreaContent,
  ScrollAreaCorner,
  ScrollAreaScrollbar,
  ScrollAreaThumb,
  ScrollAreaViewport,
  ScrollArea as ScrollRoot,
} from '@ui-sdk/react/scroll-area'
import { useCallback } from 'react'
import { axisAttributes } from '@/lib/control'
import type { StyledPart } from '@/lib/popup'
import { cn } from '@/lib/utils'

type Edge = 'xStart' | 'xEnd' | 'yStart' | 'yEnd'
type Threshold = number | Partial<Record<Edge, number>>

// These attributes can have a separate threshold on each edge.
function watchEdges(viewport: HTMLDivElement, threshold: Threshold) {
  const root = viewport.parentElement
  const update = () => {
    const x = Math.abs(viewport.scrollLeft)
    const y = viewport.scrollTop
    const width = viewport.scrollWidth - viewport.clientWidth
    const height = viewport.scrollHeight - viewport.clientHeight
    const past = (edge: Edge, distance: number) =>
      distance >
      Math.max(
        0,
        typeof threshold === 'number' ? threshold : (threshold[edge] ?? 0),
      )
    for (const part of [root, viewport]) {
      part?.toggleAttribute('data-has-overflow-x', width > 0)
      part?.toggleAttribute('data-has-overflow-y', height > 0)
      part?.toggleAttribute('data-overflow-x-start', past('xStart', x))
      part?.toggleAttribute('data-overflow-x-end', past('xEnd', width - x))
      part?.toggleAttribute('data-overflow-y-start', past('yStart', y))
      part?.toggleAttribute('data-overflow-y-end', past('yEnd', height - y))
    }
  }
  update()
  viewport.addEventListener('scroll', update)
  const resize = new ResizeObserver(update)
  resize.observe(viewport)
  if (viewport.firstElementChild) resize.observe(viewport.firstElementChild)
  return () => {
    viewport.removeEventListener('scroll', update)
    resize.disconnect()
  }
}

function ScrollArea({
  className,
  children,
  overflowEdgeThreshold = 0,
  ...props
}: StyledPart<typeof ScrollRoot> & { overflowEdgeThreshold?: Threshold }) {
  const observe = useCallback(
    (node: HTMLDivElement | null) =>
      node ? watchEdges(node, overflowEdgeThreshold) : undefined,
    [overflowEdgeThreshold],
  )
  return (
    <ScrollRoot type="auto" className={cn('relative', className)} {...props}>
      <ScrollAreaViewport
        ref={observe}
        className="size-full rounded-[inherit] transition-[color,box-shadow] outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-1"
      >
        <ScrollAreaContent>{children}</ScrollAreaContent>
      </ScrollAreaViewport>
      <ScrollBar />
      <ScrollAreaCorner />
    </ScrollRoot>
  )
}

function ScrollBar({
  className,
  orientation = 'vertical',
  keepMounted: _keepMounted, // The SDK hides the mounted track when there is no overflow.
  ...props
}: StyledPart<typeof ScrollAreaScrollbar> & { keepMounted?: boolean }) {
  return (
    <ScrollAreaScrollbar
      {...axisAttributes(orientation)}
      orientation={orientation}
      className={cn(
        'flex touch-none p-px transition-colors select-none data-horizontal:h-2.5 data-horizontal:flex-col data-horizontal:border-t data-horizontal:border-t-transparent data-vertical:h-full data-vertical:w-2.5 data-vertical:border-l data-vertical:border-l-transparent',
        className,
      )}
      {...props}
    >
      <ScrollAreaThumb
        {...axisAttributes(orientation)}
        className="relative flex-1 rounded-full bg-border"
      />
    </ScrollAreaScrollbar>
  )
}

export { ScrollArea, ScrollBar }
