'use client'

import { mergeProps, renderElement } from '@ui-sdk/react/primitive'
import { RadioGroup as Group, Radio, RadioIndicator } from '@ui-sdk/react/radio'
import * as React from 'react'
import { choiceKeys, controlRender } from '@/lib/control'
import { type HiddenInputRef, useHiddenInput } from '@/lib/hidden-input'
import type { StyledPart } from '@/lib/popup'
import { cn } from '@/lib/utils'

const RadioContext = React.createContext<ReturnType<typeof choiceKeys> | null>(
  null,
)

type GroupProps = StyledPart<typeof Group>
type RadioGroupProps<T> = Omit<
  GroupProps,
  'value' | 'defaultValue' | 'onValueChange'
> & {
  value?: T | null
  defaultValue?: T | null
  inputRef?: HiddenInputRef
  onValueChange?(
    value: T | null,
    details: Parameters<NonNullable<GroupProps['onValueChange']>>[1],
  ): void
}

function representative(inputRef: HiddenInputRef, current: string | null) {
  return (node: HTMLDivElement | null) => {
    const fields = node?.querySelectorAll<HTMLInputElement>(
      'input[data-radio-key]:enabled',
    )
    const checked =
      fields && [...fields].find((input) => input.dataset.radioKey === current)
    const field = checked ?? fields?.[0] ?? null
    if (typeof inputRef === 'function') inputRef(field)
    else if (inputRef) inputRef.current = field
  }
}

function RadioGroup<T>({
  className,
  value,
  defaultValue,
  onValueChange,
  inputRef,
  render,
  name,
  ...props
}: RadioGroupProps<T>) {
  const [keys] = React.useState(choiceKeys)
  return (
    <RadioContext.Provider value={keys}>
      <Group
        className={cn('grid w-full gap-2', className)}
        value={keys.optional(value)}
        defaultValue={keys.optional(defaultValue)}
        onValueChange={(key, details) =>
          onValueChange?.(
            key === null ? null : (keys.decode(key) as T),
            details,
          )
        }
        name={name ?? ''}
        render={
          inputRef
            ? (attrs, state) =>
                renderElement(
                  'div',
                  mergeProps(attrs, {
                    ref: representative(inputRef, state.value),
                  }),
                  render,
                  state,
                )
            : render
        }
        {...props}
      />
    </RadioContext.Provider>
  )
}

function fieldValue(value: unknown) {
  if (value == null) return ''
  if (typeof value === 'string') return value
  try {
    return JSON.stringify(value) ?? String(value)
  } catch {
    return String(value)
  }
}

type ItemProps = Omit<StyledPart<typeof Radio>, 'value' | 'ref'> & {
  value: unknown
  ref?: React.Ref<HTMLElement>
  inputRef?: HiddenInputRef
  nativeButton?: boolean
  readOnly?: boolean
  required?: boolean
}

function RadioGroupItem({
  className,
  value,
  ref,
  inputRef,
  render,
  nativeButton: _nativeButton,
  readOnly,
  required,
  onClick,
  onKeyDown,
  ...props
}: ItemProps) {
  const keys = React.useContext(RadioContext)
  if (!keys) throw new Error('A radio needs a RadioGroup')
  const key = keys.encode(value)
  const field = React.useCallback(
    (input: HTMLInputElement | null) => {
      if (input) {
        input.dataset.radioKey = key
        input.value = fieldValue(value)
        if (required) input.required = true
      }
      if (typeof inputRef === 'function') inputRef(input)
      else if (inputRef) inputRef.current = input
    },
    [inputRef, key, value, required],
  )
  const control = useHiddenInput(ref as React.Ref<HTMLButtonElement>, field)
  return (
    <Radio
      ref={control}
      value={key}
      render={controlRender('button', 'radio-group-item', render)}
      aria-readonly={readOnly || undefined}
      aria-required={required || undefined}
      onClick={(event) => {
        onClick?.(event)
        if (readOnly) event.preventDefault()
      }}
      onKeyDown={(event) => {
        onKeyDown?.(event)
        // Only Space selects a radio. Enter must not submit its form.
        if (event.key === 'Enter' || (readOnly && event.key === ' '))
          event.preventDefault()
      }}
      className={cn(
        'group/radio-group-item peer relative flex aspect-square size-4 shrink-0 rounded-full border border-input shadow-xs hover:border-ring outline-none group-has-[:focus-visible]/field-label:ring-0 group-has-[:focus-visible]/field-label:not-data-checked:border-input after:absolute after:-inset-x-3 after:-inset-y-2 focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 data-disabled:cursor-not-allowed data-disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-3 aria-invalid:ring-destructive/20 aria-invalid:aria-checked:border-primary dark:bg-input/30 dark:aria-invalid:border-destructive/50 dark:aria-invalid:ring-destructive/40 data-checked:border-primary data-checked:bg-primary data-checked:text-primary-foreground group-has-[:focus-visible]/field-label:data-checked:border-primary dark:data-checked:bg-primary',
        className,
      )}
      {...props}
    >
      <RadioIndicator
        render={controlRender('span', 'radio-group-indicator')}
        className="flex size-4 items-center justify-center"
      >
        <span className="absolute top-1/2 left-1/2 size-2 -translate-x-1/2 -translate-y-1/2 rounded-full bg-primary-foreground" />
      </RadioIndicator>
    </Radio>
  )
}

export { RadioGroup, RadioGroupItem }
