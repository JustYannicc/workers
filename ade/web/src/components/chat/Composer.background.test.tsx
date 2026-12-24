// @vitest-environment jsdom
import { act, type ComponentProps } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { saveSendKey } from '@/lib/send-key'
import { Composer } from './Composer'

let root: Root | null = null
const onSubmit = vi.fn()
const onSubmitInBackground = vi.fn()
const message = { text: 'fix the build', attachments: [] }

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.clearAllMocks()
  localStorage.clear()
  root = createRoot(document.body.appendChild(document.createElement('div')))
})
afterEach(async () => {
  if (root) await act(async () => root?.unmount())
  root = null
  document.body.innerHTML = ''
})

const render = (props: Partial<ComponentProps<typeof Composer>> = {}) =>
  act(async () =>
    root?.render(
      <Composer
        model="made-up::model"
        modelOptions={[]}
        permissionMode="manual"
        thinkingLevel="default"
        onModelChange={vi.fn()}
        onThinkingLevelChange={vi.fn()}
        onPermissionModeChange={vi.fn()}
        onSubmit={onSubmit}
        onSubmitInBackground={onSubmitInBackground}
        newChat
        initialText="fix the build"
        {...props}
      />,
    ),
  )
const enter = (init: KeyboardEventInit = {}) =>
  act(async () => {
    document.querySelector('[contenteditable="true"]')?.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'Enter',
        keyCode: 13,
        bubbles: true,
        cancelable: true,
        ...init,
      }),
    )
  })
// jsdom is no Mac: Mod is Ctrl.
const mod = { ctrlKey: true }

it('Mod+Enter in a new chat starts it in the background, Enter in front', async () => {
  await render()
  await enter(mod)
  expect(onSubmitInBackground).toHaveBeenCalledExactlyOnceWith(message)
  expect(onSubmit).not.toHaveBeenCalled()
  // The box is empty, so a second press sends nothing.
  await enter(mod)
  expect(onSubmitInBackground).toHaveBeenCalledOnce()
})

it('Mod+Enter goes on sending for whoever sends with it', async () => {
  saveSendKey('mod-enter')
  await render()
  await enter(mod)
  expect(onSubmit).toHaveBeenCalledExactlyOnceWith(message)
  expect(onSubmitInBackground).not.toHaveBeenCalled()
})

it('Mod+Alt+Enter does it under every choice, also in a started chat', async () => {
  saveSendKey('mod-enter')
  await render({ newChat: false })
  await enter({ ...mod, altKey: true })
  expect(onSubmitInBackground).toHaveBeenCalledExactlyOnceWith(message)
})

it('waits for a chat that cannot send yet, and then goes there', async () => {
  await render({ submitBlocked: true, holdSubmit: true })
  await enter(mod)
  expect(onSubmitInBackground).not.toHaveBeenCalled()
  await render()
  expect(onSubmitInBackground).toHaveBeenCalledExactlyOnceWith(message)
  expect(onSubmit).not.toHaveBeenCalled()
})

it('is plain sending where it is not offered', async () => {
  await render({ onSubmitInBackground: undefined })
  await enter(mod)
  expect(onSubmit).toHaveBeenCalledExactlyOnceWith(message)
})
