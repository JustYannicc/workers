import * as Primitive from '@ui-sdk/react/popover'
import * as React from 'react'
import { NEUTRAL_SURFACE } from '@/lib/neutral-surface'
import { popupTrigger, type StyledPart } from '@/lib/popup'
import { keepFocus } from '@/lib/popup-focus'
import { InPopup, usePopupContainer } from '@/lib/ui-scope'
import { cn } from '@/lib/utils'

type Focus =
  | boolean
  | React.RefObject<HTMLElement | null>
  | ((source: string) => void | boolean | HTMLElement | null)
type Anchor =
  | Primitive.PopoverContentProps['anchor']
  | React.RefObject<HTMLElement | null>

const FocusBack = React.createContext<{
  trigger: HTMLButtonElement | null
  source: string
  finalFocus?: Focus
}>({ trigger: null, source: '' })

function Popover({ onOpenChange, ...props }: Primitive.PopoverProps) {
  const [back] = React.useState<React.ContextType<typeof FocusBack>>(() => ({
    trigger: null,
    source: '',
  }))
  return (
    <FocusBack.Provider value={back}>
      <Primitive.Popover
        {...props}
        onOpenChange={(open, details) => {
          back.source = details.source
          onOpenChange?.(open, details)
          if (!open && !details.canceled && props.modal === true)
            keepFocus(back, details)
        }}
      />
    </FocusBack.Provider>
  )
}

function PopoverTrigger({
  nativeButton: _nativeButton, // The rendered element determines button semantics.
  render,
  ref,
  ...props
}: React.ComponentProps<typeof Primitive.PopoverTrigger> & {
  nativeButton?: boolean
}) {
  const back = React.useContext(FocusBack)
  const keep = React.useCallback(
    (element: HTMLButtonElement | null) => {
      back.trigger = element
      if (typeof ref === 'function') return ref(element)
      if (ref) ref.current = element
    },
    [back, ref],
  )
  return (
    <Primitive.PopoverTrigger
      ref={keep}
      render={popupTrigger(render)}
      {...props}
    />
  )
}

function target(
  focus: Focus | undefined,
  back: React.ContextType<typeof FocusBack>,
) {
  if (focus === false) return 'none' as const
  if (!focus || focus === true) return undefined
  return () => {
    const element =
      typeof focus === 'function' ? focus(back.source) : focus.current
    return element instanceof HTMLElement ? element : undefined
  }
}

function PopoverContent({
  className,
  children,
  align = 'center',
  side = 'bottom',
  sideOffset = 4,
  anchor,
  sticky: _sticky, // UI SDK keeps the anchor in view automatically.
  initialFocus,
  finalFocus,
  ...props
}: Omit<
  StyledPart<typeof Primitive.PopoverContent>,
  'anchor' | 'initialFocus' | 'finalFocus'
> & {
  anchor?: Anchor
  sticky?: boolean
  initialFocus?: Focus
  finalFocus?: Focus
}) {
  const back = React.useContext(FocusBack)
  React.useLayoutEffect(() => {
    back.finalFocus = finalFocus
  }, [back, finalFocus])
  const position =
    anchor && typeof anchor === 'object' && 'current' in anchor
      ? {
          getBoundingClientRect: () =>
            anchor.current?.getBoundingClientRect() ?? new DOMRect(),
        }
      : anchor
  const container = usePopupContainer()
  if (container === null) return null
  return (
    <Primitive.PopoverContent
      container={container}
      align={align}
      side={side}
      sideOffset={sideOffset}
      anchor={position}
      initialFocus={target(initialFocus, back)}
      finalFocus={target(finalFocus, back)}
      className={cn(
        NEUTRAL_SURFACE,
        'z-50 flex w-72 origin-(--transform-origin) flex-col gap-2.5 rounded-lg bg-popover p-2.5 font-inter text-sm text-popover-foreground shadow-floating ring-1 ring-popover-edge outline-hidden duration-100 data-[side=bottom]:slide-in-from-top-2 data-[side=inline-end]:slide-in-from-left-2 data-[side=inline-start]:slide-in-from-right-2 data-[side=left]:slide-in-from-right-2 data-[side=right]:slide-in-from-left-2 data-[side=top]:slide-in-from-bottom-2 data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95 data-closed:animate-out data-closed:fade-out-0 data-closed:zoom-out-95',
        className,
      )}
      {...props}
    >
      <InPopup.Provider value={true}>{children}</InPopup.Provider>
    </Primitive.PopoverContent>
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
