import type { ComponentProps, ReactElement, ReactNode } from 'react'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/shadcn/tooltip'

/** An element with a tooltip: the console's, in the form the picker's rows use. */
export function RowTooltip({
  render,
  label,
  children,
  ...content
}: {
  render: ReactElement
  label: ReactNode
  children?: ReactNode
} & Pick<
  ComponentProps<typeof TooltipContent>,
  'side' | 'align' | 'className'
>) {
  return (
    <Tooltip>
      <TooltipTrigger render={render}>{children}</TooltipTrigger>
      <TooltipContent {...content}>{label}</TooltipContent>
    </Tooltip>
  )
}
