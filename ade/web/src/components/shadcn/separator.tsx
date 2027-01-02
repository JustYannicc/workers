import { Separator as SeparatorPrimitive } from '@ui-sdk/react/separator'
import { controlRender } from '@/lib/control'
import type { StyledPart } from '@/lib/popup'
import { cn } from '@/lib/utils'

function Separator({
  className,
  orientation = 'horizontal',
  render,
  'data-slot': slot = 'separator',
  ...props
}: StyledPart<typeof SeparatorPrimitive> & { 'data-slot'?: string }) {
  return (
    <SeparatorPrimitive
      render={controlRender('div', slot, render)}
      orientation={orientation}
      className={cn(
        'shrink-0 bg-border data-horizontal:h-px data-horizontal:w-full data-vertical:w-px data-vertical:self-stretch',
        className,
      )}
      {...props}
    />
  )
}

export { Separator }
