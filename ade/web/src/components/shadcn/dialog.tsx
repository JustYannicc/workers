import { XIcon } from '@iii-workers/icons'
import * as Primitive from '@ui-sdk/react/dialog'
import * as React from 'react'
import { Button } from '@/components/shadcn/button'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/shadcn/tooltip'
import { NEUTRAL_SURFACE } from '@/lib/neutral-surface'
import {
  type FocusTarget,
  focusTarget,
  PopupPortal,
  popupTrigger,
  type StyledPart,
} from '@/lib/popup'
import { cn } from '@/lib/utils'

function Dialog({
  disablePointerDismissal,
  ...props
}: Primitive.DialogProps & { disablePointerDismissal?: boolean }) {
  return (
    <Primitive.Dialog
      closeOnOutsidePress={!disablePointerDismissal}
      {...props}
    />
  )
}

function DialogTrigger({
  render,
  nativeButton: _nativeButton,
  ...props
}: React.ComponentProps<typeof Primitive.DialogTrigger> & {
  /** The rendered element determines button semantics. */
  nativeButton?: boolean
}) {
  return <Primitive.DialogTrigger render={popupTrigger(render)} {...props} />
}

function DialogPortal(props: React.ComponentProps<typeof PopupPortal>) {
  return <PopupPortal data-slot="dialog-portal" {...props} />
}

function DialogClose({
  nativeButton: _nativeButton,
  value,
  ...props
}: React.ComponentProps<'button'> & {
  nativeButton?: boolean
  render?: React.ComponentProps<typeof Primitive.DialogClose>['render']
}) {
  return <Primitive.DialogClose value={value?.toString()} {...props} />
}

function DialogOverlay({
  className,
  ...props
}: StyledPart<typeof Primitive.DialogBackdrop>) {
  return (
    <Primitive.DialogBackdrop
      render={<div data-slot="dialog-overlay" />}
      className={cn(
        'fixed inset-0 isolate z-50 m-0 h-auto max-h-none w-auto max-w-none border-0 bg-scrim p-0 duration-100 data-open:animate-in data-open:fade-in-0 data-closed:animate-out data-closed:fade-out-0',
        className,
      )}
      {...props}
    />
  )
}

/* Centred by `inset-0` + auto margins, never by a -50% translate: a
   translate on an odd width or height lands the box on a half pixel and
   the browser blurs every line of text in it.

   The sheet is a one-column grid. The column is `minmax(0, 1fr)`, not the
   implicit `auto`: an `auto` track grows to its content's min-content width
   (grid items default to `min-width: auto`), so one nowrap value or a table
   inside a worker's card widened the whole card past the sheet's max-width
   and it rendered clipped — nothing inside could truncate because nothing
   inside was ever narrower than its content. Pinned by dialog.test.tsx.

   `--dialog-max-width` lets a caller widen the desktop dialog without a
   viewport utility of its own (the console ratchets those). */
/** `palette`: the command palette's sheet — full screen on a phone, a wide
 *  card 12vh from the top on a pointer, no padding (its field and list run
 *  edge to edge). */
const DIALOG_VARIANT = {
  default: '',
  palette:
    'flex h-full max-h-none max-w-none min-w-0 flex-col gap-0 overflow-hidden rounded-none p-0 tracking-[-0.006em] antialiased ring-0 sm:mt-[12vh] sm:mb-auto sm:h-[min(32rem,76vh)] sm:w-[min(42rem,92vw)] sm:max-w-none sm:rounded-xl sm:ring-1',
  /** `screen`: the whole screen at every width, growing down from the top,
   *  so a height set for a phone's keyboard keeps it at the top. */
  screen:
    'm-0 flex h-full max-h-none max-w-none min-w-0 flex-col overflow-hidden rounded-none sm:max-w-none',
} as const

function DialogContent({
  className,
  children,
  showCloseButton = true,
  variant = 'default',
  initialFocus,
  finalFocus,
  onFocus,
  role,
  ...props
}: Omit<
  StyledPart<typeof Primitive.DialogContent>,
  'initialFocus' | 'finalFocus'
> & {
  showCloseButton?: boolean
  initialFocus?: FocusTarget
  finalFocus?: FocusTarget
  variant?: keyof typeof DIALOG_VARIANT
}) {
  return (
    <DialogPortal>
      <DialogOverlay />
      <Primitive.DialogContent
        onFocus={(event) => {
          onFocus?.(event)
          const field = event.target
          if (
            field instanceof HTMLInputElement &&
            field.value &&
            event.currentTarget.hasAttribute('data-starting-style')
          ) {
            // UI SDK selects a filled input just after focusing it. Keep
            // its caret so typing in a newly opened form edits the value.
            const caret = field.selectionStart
            if (caret === null || caret !== field.selectionEnd) return
            queueMicrotask(() => {
              if (
                field.ownerDocument.activeElement === field &&
                field.selectionStart === 0 &&
                field.selectionEnd === field.value.length
              ) {
                field.setSelectionRange(caret, caret)
              }
            })
          }
        }}
        initialFocus={focusTarget(initialFocus)}
        finalFocus={focusTarget(finalFocus)}
        render={role ? <div role={role} /> : undefined}
        className={cn(
          NEUTRAL_SURFACE,
          'fixed inset-0 z-50 m-auto grid h-fit w-full max-w-[calc(100%-2rem)] grid-cols-[minmax(0,1fr)] gap-4 rounded-xl bg-dialog-surface p-4 font-inter text-sm text-popover-foreground ring-1 ring-dialog-edge shadow-floating duration-100 outline-none sm:max-w-[var(--dialog-max-width,24rem)] data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95 data-closed:animate-out data-closed:fade-out-0 data-closed:zoom-out-95',
          DIALOG_VARIANT[variant],
          className,
        )}
        {...props}
      >
        {children}
        {showCloseButton && <DialogDismiss />}
      </Primitive.DialogContent>
    </DialogPortal>
  )
}

function DialogDismiss() {
  const [open, setOpen] = React.useState(false)
  return (
          <Tooltip open={open} onOpenChange={setOpen}>
            <TooltipTrigger
              render={
                <Primitive.DialogClose
                  onFocus={(event) => {
                    // The dialog can place initial focus here without a Tab.
                    if (event.currentTarget.matches(':focus-visible')) setOpen(true)
                  }}
                  onBlur={() => setOpen(false)}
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
        '-mx-4 -mb-4 flex flex-col-reverse gap-2 rounded-b-xl border-t p-4 sm:flex-row sm:justify-end',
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
