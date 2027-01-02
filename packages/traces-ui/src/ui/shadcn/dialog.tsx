import { XIcon } from '@iii-workers/icons'
import * as Primitive from '@ui-sdk/react/dialog'
import { cn } from 'cn'
import type * as React from 'react'
import { createPortal } from 'react-dom'
import { NEUTRAL_SURFACE } from '../neutral-surface'
import { Button } from './button'
import { type FocusTarget, focusTarget, type StyledPart } from './popup'
import { Tooltip, TooltipContent, TooltipTrigger } from './tooltip'

const Dialog = Primitive.Dialog
const DialogTrigger = Primitive.DialogTrigger
const DialogClose = Primitive.DialogClose

function DialogPortal({
  children,
  container,
  keepMounted: _keepMounted,
  ...props
}: React.ComponentProps<'div'> & {
  container?: HTMLElement | ShadowRoot | null
  /** UI SDK controls mounting on the content itself. */
  keepMounted?: boolean
}) {
  if (typeof document === 'undefined') return null
  return createPortal(
    <div data-slot="dialog-portal" className="contents" {...props}>
      {children}
    </div>,
    container ?? document.body,
  )
}

function DialogOverlay({
  className,
  ...props
}: StyledPart<typeof Primitive.DialogBackdrop>) {
  return (
    <Primitive.DialogBackdrop
      data-slot="dialog-overlay"
      className={cn(
        'fixed inset-0 isolate z-50 bg-black/40 duration-100 dark:bg-black/60 data-open:animate-in data-open:fade-in-0 data-closed:animate-out data-closed:fade-out-0',
        className,
      )}
      {...props}
    />
  )
}

/* `--dialog-max-width` lets a caller widen the desktop dialog without a
   viewport utility of its own (the console ratchets those). */
function DialogContent({
  className,
  children,
  showCloseButton = true,
  initialFocus,
  finalFocus,
  ...props
}: Omit<
  StyledPart<typeof Primitive.DialogContent>,
  'initialFocus' | 'finalFocus'
> & {
  initialFocus?: FocusTarget
  finalFocus?: FocusTarget
  showCloseButton?: boolean
}) {
  return (
    <DialogPortal>
      <DialogOverlay />
      <Primitive.DialogContent
        initialFocus={focusTarget(initialFocus)}
        finalFocus={focusTarget(finalFocus)}
        className={cn(
          NEUTRAL_SURFACE,
          'fixed top-1/2 left-1/2 z-50 grid w-full max-w-[calc(100%-2rem)] -translate-x-1/2 -translate-y-1/2 gap-4 rounded-xl bg-dialog-surface p-4 font-inter text-sm text-popover-foreground ring-1 ring-dialog-edge duration-100 outline-none sm:max-w-[var(--dialog-max-width,24rem)] data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95 data-closed:animate-out data-closed:fade-out-0 data-closed:zoom-out-95',
          className,
        )}
        {...props}
      >
        {children}
        {showCloseButton && (
          <Tooltip>
            <TooltipTrigger
              render={
                <Primitive.DialogClose
                  data-slot="dialog-close"
                  render={
                    <Button
                      variant="ghost"
                      className="absolute top-2 right-2 text-muted-foreground hover:text-foreground"
                      size="icon-sm"
                    />
                  }
                />
              }
            >
              <XIcon />
              <span className="sr-only">Close</span>
            </TooltipTrigger>
            <TooltipContent side="bottom">Close</TooltipContent>
          </Tooltip>
        )}
      </Primitive.DialogContent>
    </DialogPortal>
  )
}

function DialogHeader({ className, ...props }: React.ComponentProps<'div'>) {
  return (
    <div
      data-slot="dialog-header"
      className={cn('flex flex-col gap-2', className)}
      {...props}
    />
  )
}

function DialogFooter({
  className,
  showCloseButton = false,
  children,
  ...props
}: React.ComponentProps<'div'> & {
  showCloseButton?: boolean
}) {
  return (
    <div
      data-slot="dialog-footer"
      className={cn(
        '-mx-4 -mb-4 flex flex-col-reverse gap-2 rounded-b-xl border-t bg-muted/50 p-4 sm:flex-row sm:justify-end',
        className,
      )}
      {...props}
    >
      {children}
      {showCloseButton && (
        <Primitive.DialogClose render={<Button variant="outline" />}>
          Close
        </Primitive.DialogClose>
      )}
    </div>
  )
}

function DialogTitle({
  className,
  ...props
}: StyledPart<typeof Primitive.DialogTitle>) {
  return (
    <Primitive.DialogTitle
      data-slot="dialog-title"
      className={cn('text-base leading-none font-medium', className)}
      {...props}
    />
  )
}

function DialogDescription({
  className,
  ...props
}: StyledPart<typeof Primitive.DialogDescription>) {
  return (
    <Primitive.DialogDescription
      data-slot="dialog-description"
      className={cn(
        'text-sm text-muted-foreground *:[a]:underline *:[a]:underline-offset-3 *:[a]:hover:text-foreground',
        className,
      )}
      {...props}
    />
  )
}

export {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogOverlay,
  DialogPortal,
  DialogTitle,
  DialogTrigger,
}
