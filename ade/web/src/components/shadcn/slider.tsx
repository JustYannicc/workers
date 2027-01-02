import {
  SliderControl,
  SliderIndicator,
  Slider as SliderRoot,
  SliderThumb,
  SliderTrack,
  type SliderValueChangeDetails,
  type SliderValueCommitDetails,
} from '@ui-sdk/react/slider'
import { Fragment } from 'react'
import { axisAttributes, controlRender } from '@/lib/control'
import type { StyledPart } from '@/lib/popup'
import { cn } from '@/lib/utils'

type SliderValue = number | readonly number[]

type SliderProps = Omit<
  StyledPart<typeof SliderRoot>,
  'value' | 'defaultValue' | 'onValueChange' | 'thumbAlignment' | 'locale'
> & {
  value?: SliderValue
  defaultValue?: SliderValue
  minStepsBetweenValues?: number
  thumbAlignment?: 'center' | 'edge' | 'edge-client-only'
  thumbCollisionBehavior?: 'push' | 'swap' | 'none'
  locale?: Intl.LocalesArgument
  onValueChange?: (
    value: SliderValue,
    details: SliderValueChangeDetails & { activeThumbIndex: number },
  ) => void
  onValueCommitted?: (
    value: SliderValue,
    details: SliderValueCommitDetails,
  ) => void
}

function values(value?: SliderValue) {
  return value === undefined || typeof value === 'number' ? value : [...value]
}

function Slider({
  className,
  defaultValue,
  value,
  min = 0,
  max = 100,
  largeStep = 10,
  minStepsBetweenValues,
  onValueChange,
  onValueCommitted,
  orientation = 'horizontal',
  thumbAlignment = 'edge',
  thumbCollisionBehavior: _thumbCollisionBehavior,
  locale,
  name,
  form,
  'aria-label': label,
  'aria-labelledby': labelledBy,
  ...props
}: SliderProps) {
  const axis = axisAttributes(orientation)
  // The SDK submits a range as "start/end". Forms here read one entry per thumb.
  const range = Array.isArray(value ?? defaultValue)
  return (
    <SliderRoot
      className={cn('data-horizontal:w-full data-vertical:h-full', className)}
      {...axis}
      orientation={orientation}
      name={range ? undefined : name}
      form={form}
      defaultValue={values(defaultValue)}
      value={values(value)}
      locale={
        locale
          ? new Intl.NumberFormat(locale).resolvedOptions().locale
          : undefined
      }
      minStepsBetweenThumbs={minStepsBetweenValues}
      largeStep={largeStep}
      aria-label={label}
      aria-labelledby={labelledBy}
      onValueChange={(next, details) =>
        onValueChange?.(next, {
          ...details,
          activeThumbIndex: details.thumb ?? -1,
        })
      }
      onValueCommit={onValueCommitted}
      min={min}
      max={max}
      thumbAlignment={
        thumbAlignment === 'edge-client-only' ? 'edge' : thumbAlignment
      }
      {...props}
    >
      <SliderControl
        {...axis}
        className="relative flex w-full touch-none items-center select-none data-disabled:opacity-50 data-vertical:h-full data-vertical:min-h-40 data-vertical:w-auto data-vertical:flex-col"
      >
        {({ value: current, disabled }) => (
          <>
            <SliderTrack
              {...axis}
              className="relative grow overflow-hidden rounded-full bg-muted select-none data-horizontal:h-1 data-horizontal:w-full data-vertical:h-full data-vertical:w-1"
            >
              <SliderIndicator
                render={controlRender('div', 'slider-range')}
                className="bg-primary select-none data-horizontal:h-full data-vertical:w-full"
              />
            </SliderTrack>
            {Array.from(
              (Array.isArray(current) ? current : [current]).keys(),
              (index) => (
                <Fragment key={index}>
                  <SliderThumb
                    {...axis}
                    index={index}
                    aria-label={label}
                    aria-labelledby={labelledBy}
                    className="relative block size-3 shrink-0 rounded-full border border-ring bg-background ring-ring/50 transition-[color,box-shadow] select-none after:absolute after:-inset-2 hover:ring-3 focus-visible:ring-3 focus-visible:outline-hidden active:ring-3 disabled:pointer-events-none disabled:opacity-50"
                  />
                  {name && Array.isArray(current) && (
                    <input
                      type="hidden"
                      name={name}
                      form={form}
                      disabled={disabled}
                      value={current[index]}
                    />
                  )}
                </Fragment>
              ),
            )}
          </>
        )}
      </SliderControl>
    </SliderRoot>
  )
}

export { Slider }
