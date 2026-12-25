// @vitest-environment jsdom
// With the switcher off our build must not render the Add-engine control — it is
// the only route to the iii Cloud sign-in, so hiding it means no sign-in button.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { __setEngineSwitcherForTests } from '@/lib/engine-switcher'
import type { EngineChoice } from '@/lib/engines'
import { EngineList } from './EngineList'

const HOME: EngineChoice = {
  id: 'home',
  name: "This ADE's engine",
  address: 'Local',
  kind: 'local',
  home: true,
}

let root: Root
let host: HTMLElement
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  __setEngineSwitcherForTests(null)
  vi.unstubAllGlobals()
})

const render = async () =>
  act(async () =>
    root.render(
      <EngineList
        choices={[HOME]}
        currentId="home"
        onSwitch={() => {}}
        onRemove={() => {}}
        onAdd={() => {}}
      />,
    ),
  )

it('hides the Add-engine control (the only route to sign-in) when off', async () => {
  __setEngineSwitcherForTests(false)
  await render()
  expect(host.querySelector('[data-engine-add]')).toBeNull()
})

it('shows Add engine when the switcher is on (so the gate is the flag)', async () => {
  __setEngineSwitcherForTests(true)
  await render()
  expect(host.querySelector('[data-engine-add]')).not.toBeNull()
})
