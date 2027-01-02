import { CheckIcon, ChevronDownIcon, ChevronUpIcon } from '@iii-workers/icons'
import * as Primitive from '@ui-sdk/react/select'
import { cn } from 'cn'
import * as React from 'react'
import { NEUTRAL_SURFACE } from '../neutral-surface'
import { keepFocus, type StyledPart } from './popup'

const Trigger = React.createContext<{ trigger: HTMLButtonElement | null }>({
  trigger: null,
})

function Select({
  onOpenChange,
  items,
  ...props
}: Omit<
  Extract<Primitive.SelectProps<string>, { multiple?: false }>,
  'items'
> & {
  items?: Record<string, string> | readonly { value: string; label: string }[]
}) {
  const [back] = React.useState<React.ContextType<typeof Trigger>>(() => ({
    trigger: null,
  }))
  const options = !items
    ? undefined
    : Array.isArray(items)
      ? [...items]
      : Object.entries(items).map(([value, label]) => ({ value, label }))
  return (
    <Trigger.Provider value={back}>
      <Primitive.Select<string>
        items={options}
        loop={false}
        modal
        onOpenChange={(open, details) => {
          onOpenChange?.(open, details)
          if (!open && !details.canceled && props.modal !== false)
            keepFocus(back, details)
        }}
        {...props}
      />
    </Trigger.Provider>
  )
}

function SelectGroup({
  className,
  ...props
}: StyledPart<typeof Primitive.SelectGroup>) {
  return (
    <Primitive.SelectGroup
      data-slot="select-group"
      className={cn('scroll-my-1 p-1', className)}
      {...props}
    />
  )
}

function SelectValue({
  className,
  ...props
}: StyledPart<typeof Primitive.SelectValue>) {
  return (
    <Primitive.SelectValue
      data-slot="select-value"
      className={cn('flex flex-1 text-left', className)}
      {...props}
    />
  )
}

function SelectTrigger({
  className,
  size = 'default',
  ref,
  children,
  ...props
}: StyledPart<typeof Primitive.SelectTrigger> & {
  size?: 'sm' | 'default'
}) {
  const back = React.useContext(Trigger)
  const keep = React.useCallback(
    (element: HTMLButtonElement | null) => {
      back.trigger = element
      if (typeof ref === 'function') return ref(element)
      if (ref) ref.current = element
    },
    [back, ref],
  )
  return (
    <Primitive.SelectTrigger
      ref={keep}
      data-slot="select-trigger"
      data-size={size}
      className={cn(
        "flex w-fit items-center justify-between gap-1.5 rounded-lg border border-input bg-transparent py-2 pr-2 pl-2.5 text-sm whitespace-nowrap transition-colors outline-none select-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-3 aria-invalid:ring-destructive/20 data-placeholder:text-muted-foreground data-[size=default]:h-8 data-[size=sm]:h-7 data-[size=sm]:rounded-[min(var(--radius-md),10px)] *:data-[slot=select-value]:line-clamp-1 *:data-[slot=select-value]:flex *:data-[slot=select-value]:items-center *:data-[slot=select-value]:gap-1.5 dark:bg-input/30 dark:hover:bg-input/50 dark:aria-invalid:border-destructive/50 dark:aria-invalid:ring-destructive/40 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      {...props}
    >
      {children}
      <ChevronDownIcon
        aria-hidden
        className="pointer-events-none size-4 text-muted-foreground"
      />
    </Primitive.SelectTrigger>
  )
}

function SelectContent({
  className,
  children,
  side = 'bottom',
  sideOffset = 4,
  align = 'center',
  alignOffset = 0,
  alignItemWithTrigger = true,
  ...props
}: StyledPart<typeof Primitive.SelectContent>) {
  return (
    <Primitive.SelectContent
      side={side}
      sideOffset={sideOffset}
      align={align}
      alignOffset={alignOffset}
      alignItemWithTrigger={alignItemWithTrigger}
      data-align-trigger={alignItemWithTrigger}
      className={cn(
        NEUTRAL_SURFACE,
        'font-inter',
        'relative isolate z-50 max-h-(--available-height) w-(--anchor-width) min-w-36 origin-(--transform-origin) overflow-x-hidden overflow-y-auto rounded-lg bg-popover text-popover-foreground shadow-md ring-1 ring-popover-edge duration-100 data-[align-trigger=true]:animate-none data-[side=bottom]:slide-in-from-top-2 data-[side=inline-end]:slide-in-from-left-2 data-[side=inline-start]:slide-in-from-right-2 data-[side=left]:slide-in-from-right-2 data-[side=right]:slide-in-from-left-2 data-[side=top]:slide-in-from-bottom-2 data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95 data-closed:animate-out data-closed:fade-out-0 data-closed:zoom-out-95',
        className,
      )}
      {...props}
    >
      <SelectScrollUpButton />
      {children}
      <SelectScrollDownButton />
    </Primitive.SelectContent>
  )
}

function SelectLabel({
  className,
  ...props
}: StyledPart<typeof Primitive.SelectGroupLabel>) {
  return (
    <Primitive.SelectGroupLabel
      data-slot="select-label"
      className={cn('px-1.5 py-1 text-xs text-muted-foreground', className)}
      {...props}
    />
  )
}

function SelectItem({
  className,
  children,
  ...props
}: StyledPart<typeof Primitive.SelectItem<string>>) {
  return (
    <Primitive.SelectItem
      data-slot="select-item"
      className={cn(
        "relative flex w-full cursor-default items-center gap-1.5 rounded-md py-1 pr-8 pl-1.5 text-sm outline-hidden select-none focus:bg-muted focus:text-foreground data-highlighted:bg-muted data-highlighted:text-foreground not-data-[variant=destructive]:focus:**:text-foreground data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4 *:[span]:last:flex *:[span]:last:items-center *:[span]:last:gap-2",
        className,
      )}
      {...props}
    >
      <Primitive.SelectItemText className="flex flex-1 shrink-0 gap-2 whitespace-nowrap">
        {children}
      </Primitive.SelectItemText>
      <Primitive.SelectItemIndicator
        render={
          <span className="pointer-events-none absolute right-2 flex size-4 items-center justify-center" />
        }
      >
        <CheckIcon className="pointer-events-none" />
      </Primitive.SelectItemIndicator>
    </Primitive.SelectItem>
  )
}

function SelectSeparator({
  className,
  ...props
}: StyledPart<typeof Primitive.SelectSeparator>) {
  return (
    <Primitive.SelectSeparator
      data-slot="select-separator"
      className={cn('pointer-events-none -mx-1 my-1 h-px bg-border', className)}
      {...props}
    />
  )
}

function SelectScrollUpButton({
  className,
  ...props
}: StyledPart<typeof Primitive.SelectScrollUpArrow>) {
  return (
    <Primitive.SelectScrollUpArrow
      data-slot="select-scroll-up-button"
      className={cn(
        "top-0 z-10 flex w-full cursor-default items-center justify-center bg-popover py-1 [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      {...props}
    >
      <ChevronUpIcon />
    </Primitive.SelectScrollUpArrow>
  )
}

function SelectScrollDownButton({
  className,
  ...props
}: StyledPart<typeof Primitive.SelectScrollDownArrow>) {
  return (
    <Primitive.SelectScrollDownArrow
      data-slot="select-scroll-down-button"
      className={cn(
        "bottom-0 z-10 flex w-full cursor-default items-center justify-center bg-popover py-1 [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      {...props}
    >
      <ChevronDownIcon />
    </Primitive.SelectScrollDownArrow>
  )
}

export {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectLabel,
  SelectScrollDownButton,
  SelectScrollUpButton,
  SelectSeparator,
  SelectTrigger,
  SelectValue,
}
