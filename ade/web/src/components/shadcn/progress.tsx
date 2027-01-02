import {
  ProgressIndicator as Indicator,
  ProgressLabel as Label,
  Progress as ProgressRoot,
  ProgressTrack as Track,
  ProgressValue as Value,
} from '@ui-sdk/react/progress'
import type { StyledPart } from '@/lib/popup'
import { cn } from '@/lib/utils'

function Progress({
  className,
  children,
  value,
  getAriaValueText,
  min = 0,
  max = 100,
  format,
  locale,
  ...props
}: Omit<StyledPart<typeof ProgressRoot>, 'locale' | 'format'> & {
  format?: Intl.NumberFormatOptions
  locale?: Intl.LocalesArgument
  getAriaValueText?: (formatted: string, value: number | null) => string
}) {
  const formatter = format && new Intl.NumberFormat(locale, format)
  return (
    <ProgressRoot
      min={min}
      max={max}
      format={
        formatter &&
        ((raw) => formatter.format(Math.min(max, Math.max(min, raw))))
      }
      value={Number.isFinite(value) ? value : null}
      locale={
        locale
          ? new Intl.NumberFormat(locale).resolvedOptions().locale
          : undefined
      }
      getValueLabel={(raw, { formatted }) =>
        getAriaValueText?.(formatted, raw) ??
        (raw === null ? 'indeterminate progress' : formatted)
      }
      className={cn('flex flex-wrap gap-3', className)}
      {...props}
    >
      {children}
      <ProgressTrack>
        <ProgressIndicator />
      </ProgressTrack>
    </ProgressRoot>
  )
}

function ProgressTrack({ className, ...props }: StyledPart<typeof Track>) {
  return (
    <Track
      className={cn(
        'relative flex h-1 w-full items-center overflow-x-hidden rounded-full bg-muted',
        className,
      )}
      {...props}
    />
  )
}

function ProgressIndicator({
  className,
  ...props
}: StyledPart<typeof Indicator>) {
  return (
    <Indicator
      className={cn(
        // No value: a short segment slides across instead (`progress-indeterminate`).
        'h-full bg-primary transition-[width,transform] duration-200 ease-out motion-reduce:transition-none data-indeterminate:progress-indeterminate',
        className,
      )}
      {...props}
    />
  )
}

function ProgressLabel({ className, ...props }: StyledPart<typeof Label>) {
  return <Label className={cn('text-sm font-medium', className)} {...props} />
}

function ProgressValue({
  className,
  children,
  ...props
}: Omit<StyledPart<typeof Value>, 'children'> & {
  children?:
    | null
    | ((formatted: string | null, value: number | null) => React.ReactNode)
}) {
  return (
    <Value
      className={cn(
        'ml-auto text-sm text-muted-foreground tabular-nums',
        className,
      )}
      {...props}
    >
      {children
        ? ({ text, value }) =>
            children(value === null ? 'indeterminate' : text, value)
        : undefined}
    </Value>
  )
}

export {
  Progress,
  ProgressIndicator,
  ProgressLabel,
  ProgressTrack,
  ProgressValue,
}
