import * as Primitive from '@ui-sdk/react/popover'
import { cn } from 'cn'
import type * as React from 'react'
import { NEUTRAL_SURFACE } from '../neutral-surface'
import { type FocusTarget, focusTarget, type StyledPart } from './popup'

const Popover = Primitive.Popover
const PopoverTrigger = Primitive.PopoverTrigger

function PopoverContent({
  className,
  align = 'center',
  side = 'bottom',
  sideOffset = 4,
  sticky: _sticky, // UI SDK handles placement.
  initialFocus,
  finalFocus,
  ...props
}: Omit<
  StyledPart<typeof Primitive.PopoverContent>,
  'initialFocus' | 'finalFocus'
> & {
  sticky?: boolean
  initialFocus?: FocusTarget
  finalFocus?: FocusTarget
}) {
  return (
    <Primitive.PopoverContent
      align={align}
      side={side}
      sideOffset={sideOffset}
      initialFocus={focusTarget(initialFocus)}
      finalFocus={focusTarget(finalFocus)}
      className={cn(
        NEUTRAL_SURFACE,
        'z-50 flex w-72 origin-(--transform-origin) flex-col gap-2.5 rounded-xl bg-popover p-2.5 font-inter text-sm text-popover-foreground shadow-md ring-1 ring-popover-edge outline-hidden duration-100 data-[side=bottom]:slide-in-from-top-2 data-[side=inline-end]:slide-in-from-left-2 data-[side=inline-start]:slide-in-from-right-2 data-[side=left]:slide-in-from-right-2 data-[side=right]:slide-in-from-left-2 data-[side=top]:slide-in-from-bottom-2 data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95 data-closed:animate-out data-closed:fade-out-0 data-closed:zoom-out-95',
        className,
      )}
      {...props}
    />
  )
}

function PopoverHeader({ className, ...props }: React.ComponentProps<'div'>) {
  return (
    <div
      data-slot="popover-header"
      className={cn('flex flex-col gap-0.5 text-sm', className)}
      {...props}
    />
  )
}

function PopoverTitle({
  className,
  ...props
}: StyledPart<typeof Primitive.PopoverTitle>) {
  return (
    <Primitive.PopoverTitle
      data-slot="popover-title"
      className={cn('font-medium', className)}
      {...props}
    />
  )
}

function PopoverDescription({
  className,
  ...props
}: StyledPart<typeof Primitive.PopoverDescription>) {
  return (
    <Primitive.PopoverDescription
      data-slot="popover-description"
      className={cn('text-muted-foreground', className)}
      {...props}
    />
  )
}

export {
  Popover,
  PopoverContent,
  PopoverDescription,
  PopoverHeader,
  PopoverTitle,
  PopoverTrigger,
}
