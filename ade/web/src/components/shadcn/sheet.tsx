'use client'

import { XIcon } from '@iii-workers/icons'
import * as Primitive from '@ui-sdk/react/dialog'
import { mergeProps } from '@ui-sdk/react/primitive'
import * as React from 'react'
import { Button } from '@/components/shadcn/button'
import { useVisualViewportFit } from '@/hooks/use-visual-viewport-fit'
import {
  type FocusTarget,
  focusTarget,
  PopupPortal,
  type StyledPart,
} from '@/lib/popup'
import { cn } from '@/lib/utils'
import {
  Dialog as Sheet,
  DialogClose as SheetClose,
  DialogTrigger as SheetTrigger,
} from './dialog'

function SheetPortal(props: React.ComponentProps<typeof PopupPortal>) {
  return <PopupPortal data-slot="sheet-portal" {...props} />
}

// Fit only while mounted, including when a controlled panel opens again.
function PhonePanel(props: React.ComponentProps<'div'>) {
  const ref = React.useRef<HTMLDivElement>(null)
  useVisualViewportFit(ref)
  return <div {...mergeProps(props, { ref })} />
}

const phonePanelClasses = {
  drawer:
    'top-0 right-0 w-[min(calc(100vw-48px),380px)] bg-popover shadow-floating',
  page: 'inset-0 w-screen bg-background',
}

function SheetPopup({
  children,
  fitViewport,
  phonePanel,
  className,
  initialFocus,
  finalFocus,
  ...props
}: Omit<
  StyledPart<typeof Primitive.DialogContent>,
  'initialFocus' | 'finalFocus'
> & {
  fitViewport?: boolean
  phonePanel?: keyof typeof phonePanelClasses
  initialFocus?: FocusTarget
  finalFocus?: FocusTarget
}) {
  return (
    <Primitive.DialogContent
      render={fitViewport || phonePanel ? <PhonePanel /> : undefined}
      className={cn(
        phonePanel &&
          'fixed z-50 flex h-dvh flex-col font-sans text-ink transition-transform duration-(--motion-duration-panel) ease-(--motion-ease-enter) focus:outline-none side-panel-safe-area data-ending-style:translate-x-full data-starting-style:translate-x-full motion-reduce:transition-none',
        phonePanel && phonePanelClasses[phonePanel],
        className,
      )}
      initialFocus={focusTarget(initialFocus)}
      finalFocus={focusTarget(finalFocus)}
      {...props}
    >
      {children}
    </Primitive.DialogContent>
  )
}

function SheetOverlay({
  className,
  ...props
}: StyledPart<typeof Primitive.DialogBackdrop>) {
  return (
    <Primitive.DialogBackdrop
      data-slot="sheet-overlay"
      className={cn(
        'fixed inset-0 z-50 bg-scrim transition-opacity duration-150 data-ending-style:opacity-0 data-starting-style:opacity-0 supports-backdrop-filter:backdrop-blur-xs',
        className,
      )}
      {...props}
    />
  )
}

function SheetContent({
  className,
  children,
  side = 'right',
  showCloseButton = true,
  ...props
}: React.ComponentProps<typeof SheetPopup> & {
  side?: 'top' | 'right' | 'bottom' | 'left'
  showCloseButton?: boolean
}) {
  return (
    <SheetPortal>
      <SheetOverlay />
      <SheetPopup
        data-slot="sheet-content"
        data-side={side}
        className={cn(
          'fixed z-50 flex flex-col gap-4 bg-popover bg-clip-padding text-sm text-popover-foreground shadow-lg transition duration-200 ease-in-out data-ending-style:opacity-0 data-starting-style:opacity-0 data-[side=bottom]:inset-x-0 data-[side=bottom]:bottom-0 data-[side=bottom]:h-auto data-[side=bottom]:border-t data-[side=bottom]:data-ending-style:translate-y-[2.5rem] data-[side=bottom]:data-starting-style:translate-y-[2.5rem] data-[side=left]:inset-y-0 data-[side=left]:left-0 data-[side=left]:h-full data-[side=left]:w-3/4 data-[side=left]:border-r data-[side=left]:data-ending-style:translate-x-[-2.5rem] data-[side=left]:data-starting-style:translate-x-[-2.5rem] data-[side=right]:inset-y-0 data-[side=right]:right-0 data-[side=right]:h-full data-[side=right]:w-3/4 data-[side=right]:border-l data-[side=right]:data-ending-style:translate-x-[2.5rem] data-[side=right]:data-starting-style:translate-x-[2.5rem] data-[side=top]:inset-x-0 data-[side=top]:top-0 data-[side=top]:h-auto data-[side=top]:border-b data-[side=top]:data-ending-style:translate-y-[-2.5rem] data-[side=top]:data-starting-style:translate-y-[-2.5rem] data-[side=left]:sm:max-w-sm data-[side=right]:sm:max-w-sm',
          className,
        )}
        {...props}
      >
        {children}
        {showCloseButton && (
          <SheetClose
            data-slot="sheet-close"
            render={
              <Button
                variant="ghost"
                className="absolute top-3 right-3"
                size="icon-sm"
              />
            }
          >
            <XIcon />
            <span className="sr-only">Close</span>
          </SheetClose>
        )}
      </SheetPopup>
    </SheetPortal>
  )
}

function SheetHeader({ className, ...props }: React.ComponentProps<'div'>) {
  return (
    <div
      data-slot="sheet-header"
      className={cn('flex flex-col gap-0.5 p-4', className)}
      {...props}
    />
  )
}

function SheetFooter({ className, ...props }: React.ComponentProps<'div'>) {
  return (
    <div
      data-slot="sheet-footer"
      className={cn('mt-auto flex flex-col gap-2 p-4', className)}
      {...props}
    />
  )
}

function SheetTitle({
  className,
  ...props
}: StyledPart<typeof Primitive.DialogTitle>) {
  return (
    <Primitive.DialogTitle
      data-slot="sheet-title"
      className={cn('text-base font-medium text-foreground', className)}
      {...props}
    />
  )
}

function SheetDescription({
  className,
  ...props
}: StyledPart<typeof Primitive.DialogDescription>) {
  return (
    <Primitive.DialogDescription
      data-slot="sheet-description"
      className={cn('text-sm text-muted-foreground', className)}
      {...props}
    />
  )
}

export {
  Sheet,
  SheetClose,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  // The console's bottom sheet and phone panels compose the portal and
  // overlay with their own popup layout.
  SheetOverlay,
  SheetPopup,
  SheetPortal,
  SheetTitle,
  SheetTrigger,
}
