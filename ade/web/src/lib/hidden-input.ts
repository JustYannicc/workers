import { type Ref, useCallback } from 'react'

export type HiddenInputRef = Ref<HTMLInputElement>

function give<T>(ref: Ref<T> | undefined, value: T | null) {
  if (typeof ref === 'function') ref(value)
  else if (ref) ref.current = value
}

/**
 * A ref for a UI SDK switch or checkbox that hands on the native field as
 * well. It takes part in forms, and stands right behind the control.
 */
export function useHiddenInput(
  controlRef: Ref<HTMLButtonElement> | undefined,
  inputRef: HiddenInputRef | undefined,
) {
  return useCallback(
    (control: HTMLButtonElement | null) => {
      give(controlRef, control)
      const field = control?.nextElementSibling
      give(inputRef, field instanceof HTMLInputElement ? field : null)
    },
    [controlRef, inputRef],
  )
}
