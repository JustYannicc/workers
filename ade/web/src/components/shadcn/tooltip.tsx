'use client'

import * as Primitive from '@ui-sdk/react/tooltip'
import * as React from 'react'
import { popupTrigger, type StyledPart } from '@/lib/popup'
import { usePopupContainer } from '@/lib/ui-scope'
import { cn } from '@/lib/utils'

type Timing = { delay?: number; closeDelay?: number }
type TriggerOptions = Timing & { closeOnClick?: boolean; disabled?: boolean }
const Defaults = React.createContext<Timing>({ delay: 0 })
const Configure = React.createContext<React.Dispatch<TriggerOptions> | null>(
  null,
)

function TooltipProvider({
  children,
  delay = 0,
  closeDelay,
  timeout: _timeout, // UI SDK groups consecutive hovers automatically.
}: Timing & { children?: React.ReactNode; timeout?: number }) {
  const timing = React.useMemo(
    () => ({ delay, closeDelay }),
    [delay, closeDelay],
  )
  return <Defaults.Provider value={timing}>{children}</Defaults.Provider>
}

function Tooltip({ disabled, ...props }: Primitive.TooltipProps) {
  const defaults = React.useContext(Defaults)
  const [trigger, configure] = React.useState<TriggerOptions>({})
  return (
    <Configure.Provider value={configure}>
      <Primitive.Tooltip
        delay={trigger.delay ?? defaults.delay}
        closeDelay={trigger.closeDelay ?? defaults.closeDelay}
        closeOnPress={trigger.closeOnClick}
        disabled={disabled || trigger.disabled}
        {...props}
      />
    </Configure.Provider>
  )
}

function TooltipTrigger({
  delay,
  closeDelay,
  closeOnClick,
  disabled,
  render,
  ...props
}: React.ComponentProps<typeof Primitive.TooltipTrigger> & TriggerOptions) {
  const configure = React.useContext(Configure)
  // Worker pages set timing on the trigger. UI SDK reads it on the root.
  React.useLayoutEffect(() => {
    if (
      !configure ||
      (delay === undefined &&
        closeDelay === undefined &&
        closeOnClick === undefined &&
        disabled === undefined)
    )
      return
    configure({ delay, closeDelay, closeOnClick, disabled })
    return () => configure({})
  }, [configure, delay, closeDelay, closeOnClick, disabled])
  return <Primitive.TooltipTrigger render={popupTrigger(render)} {...props} />
}

function TooltipContent({
  className,
  side = 'top',
  sideOffset = 4,
  align = 'center',
  children,
  ...props
}: StyledPart<typeof Primitive.TooltipContent>) {
  const container = usePopupContainer()
  if (container === null) return null
  return (
    <Primitive.TooltipContent
      container={container}
      side={side}
      sideOffset={sideOffset}
      align={align}
      className={cn(
        'z-50 inline-flex w-fit max-w-xs origin-(--transform-origin) items-center gap-1.5 rounded-md bg-popover px-3 py-1.5 text-xs text-popover-foreground shadow-floating ring-1 ring-popover-edge has-data-[slot=kbd]:pr-1.5 data-[side=bottom]:slide-in-from-top-2 data-[side=inline-end]:slide-in-from-left-2 data-[side=inline-start]:slide-in-from-right-2 data-[side=left]:slide-in-from-right-2 data-[side=right]:slide-in-from-left-2 data-[side=top]:slide-in-from-bottom-2 **:data-[slot=kbd]:relative **:data-[slot=kbd]:isolate **:data-[slot=kbd]:z-50 **:data-[slot=kbd]:rounded-sm data-[state=delayed-open]:animate-in data-[state=delayed-open]:fade-in-0 data-[state=delayed-open]:zoom-in-95 data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95 data-closed:animate-out data-closed:fade-out-0 data-closed:zoom-out-95',
        className,
      )}
      {...props}
    >
      {/* Closed tips stay mounted. Only load remote cards and images on demand. */}
      {({ open }) =>
        open && (
          <>
            {children}
            <Primitive.TooltipArrow className="z-50 size-2.5 translate-y-[calc(-50%-2px)] rotate-45 rounded-[2px] bg-popover fill-popover data-[side=bottom]:top-1 data-[side=inline-end]:-left-1 data-[side=inline-end]:translate-y-0 data-[side=inline-start]:-right-1 data-[side=inline-start]:translate-y-0 data-[side=left]:-right-1 data-[side=left]:translate-y-0 data-[side=right]:-left-1 data-[side=right]:translate-y-0 data-[side=top]:-bottom-2.5" />
          </>
        )
      }
    </Primitive.TooltipContent>
  )
}

export { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger }
