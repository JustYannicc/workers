// @vitest-environment jsdom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { expect, it, vi } from 'vitest'
import { PermissionModeUnsure } from './PermissionModeUnsure'

it('names the mode that may still come, and sets the one that shows', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  const onKeep = vi.fn()
  const onDismiss = vi.fn()
  const host = document.createElement('div')
  const root = createRoot(host)
  await act(async () =>
    root.render(
      <PermissionModeUnsure
        asked="full"
        shown="manual"
        onKeep={onKeep}
        onDismiss={onDismiss}
      />,
    ),
  )
  expect(host.textContent).toContain('may still change to Full')
  const press = (label: string) =>
    act(async () =>
      [...host.querySelectorAll('button')]
        .find((button) => button.textContent === label)
        ?.click(),
    )
  await press('Set Manual')
  expect(onKeep).toHaveBeenCalledOnce()
  expect(onDismiss).not.toHaveBeenCalled()
  await press('Dismiss')
  expect(onDismiss).toHaveBeenCalledOnce()
  await act(async () => root.unmount())
  vi.unstubAllGlobals()
})
