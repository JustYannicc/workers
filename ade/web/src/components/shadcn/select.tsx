import { CheckIcon, ChevronDownIcon, ChevronUpIcon } from '@iii-workers/icons'
import * as Primitive from '@ui-sdk/react/select'
import * as React from 'react'
import { NEUTRAL_SURFACE } from '@/lib/neutral-surface'
import { popupTrigger, type StyledPart } from '@/lib/popup'
import { keepFocus } from '@/lib/popup-focus'
import { InPopup, usePopupContainer } from '@/lib/ui-scope'
import { cn } from '@/lib/utils'

type Option<T> = { value: T; label: React.ReactNode; disabled?: boolean }
type Items<T> = Record<string, React.ReactNode> | readonly Option<T>[]
const Labels = React.createContext(new Map<string, React.ReactNode>())
const FocusBack = React.createContext<{ trigger: HTMLButtonElement | null }>({
  trigger: null,
})

function Select<T extends string = string>({
  items,
  onOpenChange,
  ...props
}: Omit<Extract<Primitive.SelectProps<T>, { multiple?: false }>, 'items'> & {
  items?: Items<T>
}) {
  const [back] = React.useState<React.ContextType<typeof FocusBack>>(() => ({
    trigger: null,
  }))
  const { labels, data } = React.useMemo(() => {
    const options: readonly Option<T>[] | undefined = !items
      ? undefined
      : Array.isArray(items)
        ? items
        : Object.entries(items).map(([value, label]) => ({
            value: value as T,
            label,
          }))
    const labels = new Map<string, React.ReactNode>()
    const data = options?.map(({ value, label, disabled }) => {
      labels.set(value, label)
      return {
        value,
        label: typeof label === 'string' ? label : String(value),
        disabled,
      }
    })
    return { labels, data }
  }, [items])
  return (
    <FocusBack.Provider value={back}>
      <Labels.Provider value={labels}>
        <Primitive.Select<T>
          loop={false}
          modal
          {...props}
          items={data}
          onOpenChange={(open, details) => {
            onOpenChange?.(open, details)
            if (!open && !details.canceled && props.modal !== false)
              keepFocus(back, details)
          }}
        />
      </Labels.Provider>
    </FocusBack.Provider>
  )
}

// The mobile sheet opener and its desktop select share the same trigger.
export function pickerTriggerClasses(
  appearance: 'default' | 'inline',
  disabled?: boolean,
  className?: string,
) {
  return cn(
    appearance === 'inline'
      ? 'relative inline-flex min-h-5.5 min-w-0 items-center border-dashed border-b border-ink-faint/50 px-0.5 font-inter text-base font-medium text-ink hover:border-input focus-visible:outline-none focus-visible:ring-3 focus-visible:ring-ring/50 aria-expanded:border-input sm:text-sm'
      : 'inline-flex h-9 w-full items-center justify-between gap-x-2 rounded-sm px-3 font-inter text-sm text-ink transition-colors hover:bg-surface-hover focus-visible:outline-none focus-visible:ring-3 focus-visible:ring-ring/50 aria-expanded:bg-surface-selected',
    disabled && 'pointer-events-none opacity-40',
    className,
  )
}

export function SelectPickerTrigger({
  appearance,
  className,
  disabled,
  ...props
}: StyledPart<typeof SelectButton> & { appearance: 'default' | 'inline' }) {
  const Trigger = appearance === 'inline' ? SelectButton : SelectTrigger
  return (
    <Trigger
      className={pickerTriggerClasses(appearance, disabled, className)}
      disabled={disabled}
      {...props}
    />
  )
}

function SelectButton({
  ref,
  render,
  ...props
}: React.ComponentProps<typeof Primitive.SelectTrigger>) {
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
    <Primitive.SelectTrigger
      ref={keep}
      render={popupTrigger(render)}
      {...props}
    />
  )
}

function SelectGroup({
  className,
  ...props
}: StyledPart<typeof Primitive.SelectGroup>) {
  return (
    <Primitive.SelectGroup
      data-slot="select-group"
      className={cn('scroll-my-1 p-1.5', className)}
      {...props}
    />
  )
}

function SelectValue({
  className,
  placeholder,
  children,
  ...props
}: Omit<
  StyledPart<typeof Primitive.SelectValue>,
  'placeholder' | 'children'
> & {
  placeholder?: React.ReactNode
  children?: React.ReactNode | ((value: unknown) => React.ReactNode)
}) {
  const labels = React.useContext(Labels)
  return (
    <Primitive.SelectValue
      className={cn('flex flex-1 text-left', className)}
      {...props}
    >
      {(state) => {
        if (typeof children === 'function') return children(state.value)
        if (children != null) return children
        if (state.placeholder) return placeholder
        return (
          labels.get(String(state.value)) ??
          (state.label || String(state.value))
        )
      }}
    </Primitive.SelectValue>
  )
}

function SelectTrigger({
  className,
  size = 'default',
  children,
  ...props
}: StyledPart<typeof SelectButton> & {
  size?: 'sm' | 'default'
}) {
  return (
    <SelectButton
      data-slot="select-trigger"
      data-size={size}
      className={cn(
        "flex w-fit items-center justify-between gap-1.5 rounded-field border border-input bg-transparent shadow-xs py-2 pr-2 pl-2.5 text-sm whitespace-nowrap transition-colors outline-none select-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/20 disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-3 aria-invalid:ring-destructive/20 data-placeholder:text-muted-foreground data-[size=default]:h-9 data-[size=sm]:h-7 data-[size=sm]:rounded-[min(var(--radius-md),10px)] *:data-[slot=select-value]:line-clamp-1 *:data-[slot=select-value]:flex *:data-[slot=select-value]:items-center *:data-[slot=select-value]:gap-1.5 dark:bg-input/30 dark:hover:bg-input/50 dark:aria-invalid:border-destructive/50 dark:aria-invalid:ring-destructive/40 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      {...props}
    >
      {children}
      <ChevronDownIcon
        aria-hidden
        className="pointer-events-none size-4 text-muted-foreground"
      />
    </SelectButton>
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
  collisionBoundary: _boundary, // UI SDK measures space against the viewport.
  collisionPadding = 8,
  ...props
}: StyledPart<typeof Primitive.SelectContent> & {
  collisionBoundary?: Element | null
}) {
  return (
    <Primitive.SelectContent
      container={usePopupContainer()}
      side={side}
      sideOffset={sideOffset}
      align={align}
      alignOffset={alignOffset}
      alignItemWithTrigger={alignItemWithTrigger}
      collisionPadding={collisionPadding}
      data-align-trigger={alignItemWithTrigger}
      className={cn(
        NEUTRAL_SURFACE,
        'font-inter',
        'relative isolate z-50 max-h-(--available-height) w-(--anchor-width) min-w-36 origin-(--transform-origin) overflow-x-hidden overflow-y-auto overscroll-contain rounded-lg bg-popover p-1.5 text-popover-foreground shadow-floating ring-1 ring-popover-edge duration-100 data-[align-trigger=true]:animate-none data-[side=bottom]:slide-in-from-top-2 data-[side=inline-end]:slide-in-from-left-2 data-[side=inline-start]:slide-in-from-right-2 data-[side=left]:slide-in-from-right-2 data-[side=right]:slide-in-from-left-2 data-[side=top]:slide-in-from-bottom-2 data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95 data-closed:animate-out data-closed:fade-out-0 data-closed:zoom-out-95',
        className,
      )}
      {...props}
    >
      <InPopup.Provider value={true}>
        <SelectScrollUpButton />
        {children}
        <SelectScrollDownButton />
      </InPopup.Provider>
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
}: Omit<StyledPart<typeof Primitive.SelectItem<string>>, 'value'> & {
  value: string
}) {
  return (
    <Primitive.SelectItem
      data-slot="select-item"
      className={cn(
        "relative flex w-full cursor-default items-center gap-2.5 rounded-sm py-2 pr-8 pl-2.5 text-sm outline-hidden select-none focus:bg-surface-hover focus:text-foreground data-highlighted:bg-surface-hover data-highlighted:text-foreground not-data-[variant=destructive]:focus:**:text-foreground data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4 *:[span]:last:flex *:[span]:last:items-center *:[span]:last:gap-2",
        className,
      )}
      {...props}
    >
      <Primitive.SelectItemText className="flex flex-1 shrink-0 gap-2 whitespace-nowrap">
        {children}
      </Primitive.SelectItemText>
      <Primitive.SelectItemIndicator
        render={
          <span className="pointer-events-none absolute right-3 flex size-4 items-center justify-center" />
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
  SelectButton,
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
