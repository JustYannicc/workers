// @vitest-environment jsdom
import { act, useState } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { ComposerEffortColumn } from './ComposerEffortColumn'
import { ComposerPickerFooter } from './ComposerPickerFooter'
import { describeComposerEffort } from './describeComposerEffort'
import type {
  ProviderOptionDescriptor,
  ProviderOptionSelection,
} from './lib/types'
import type { TraitsSelectionInput } from './traits'

vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
Element.prototype.scrollIntoView = () => {}

const CLAUDE: ProviderOptionDescriptor[] = [
  {
    id: 'effort',
    label: 'Reasoning',
    type: 'select',
    options: [
      { id: 'medium', label: 'Medium', isDefault: true },
      { id: 'high', label: 'High' },
      { id: 'xhigh', label: 'Extra High' },
    ],
  },
  {
    id: 'mode',
    label: 'Mode',
    type: 'select',
    role: 'mode',
    options: [
      { id: 'ask', label: 'Ask first', isDefault: true },
      { id: 'plan', label: 'Plan' },
    ],
  },
  { id: 'thinkingNotes', label: 'Show thinking', type: 'boolean' },
  { id: 'fastMode', label: 'Fast Mode', type: 'boolean' },
  { id: 'ultracode', label: 'Ultracode', type: 'boolean' },
]

let root: Root
let host: HTMLDivElement
let chosen: ReadonlyArray<ProviderOptionSelection> | undefined
let traits: TraitsSelectionInput

function Picker({ options }: { options: ProviderOptionDescriptor[] }) {
  const [modelOptions, setModelOptions] =
    useState<ReadonlyArray<ProviderOptionSelection>>()
  chosen = modelOptions
  traits = {
    instanceId: 'claude-code',
    model: 'a::opus',
    models: [
      {
        slug: 'a::opus',
        name: 'Opus',
        capabilities: { optionDescriptors: options },
      },
    ],
    modelOptions,
    onModelOptionsChange: setModelOptions,
  }
  return (
    <TooltipProvider>
      <ComposerEffortColumn traits={traits} />
      <ComposerPickerFooter traits={traits} />
    </TooltipProvider>
  )
}
const open = (options = CLAUDE) =>
  act(async () => root.render(<Picker options={options} />))
const get = (selector: string) => {
  const found = document.querySelector<HTMLElement>(selector)
  if (!found) throw new Error(`${selector} is missing`)
  return found
}
const named = (text: string) => {
  const found = [...document.querySelectorAll('button')].find((el) =>
    el.textContent?.includes(text),
  )
  if (!found) throw new Error(`${text} is missing`)
  return found
}
const click = (element: HTMLElement) => act(async () => element.click())
const chosenFor = (id: string) =>
  chosen?.find((selection) => selection.id === id)?.value

beforeEach(() => {
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
})

it('lists the levels, marks the default and takes a pick', async () => {
  await open()
  expect(
    [...host.querySelectorAll('[data-effort-level]')].map((el) =>
      el.getAttribute('data-effort-level'),
    ),
  ).toEqual(['Medium', 'High', 'Extra High'])
  expect(get('[data-effort-level="Medium"]').ariaChecked).toBe('true')
  await click(get('[data-effort-level="Extra High"]'))
  expect(chosenFor('effort')).toBe('xhigh')
})

it('has Ultracode and Fast in the footer, each a click away', async () => {
  await open()
  await click(named('Ultracode'))
  await click(named('Fast'))
  expect(chosenFor('ultracode')).toBe(true)
  expect(chosenFor('fastMode')).toBe(true)
  expect(describeComposerEffort(traits, 'label', 'sm').detail).toContain(
    'Ultracode',
  )
  await click(named('Ultracode'))
  expect(chosenFor('ultracode')).toBe(false)
})

it('draws an option it has never heard of', async () => {
  await open()
  const mode = get('[aria-label="Mode: Ask first"]')
  expect(mode.textContent).toContain('Ask first')
  await click(get('[role="switch"][aria-label="Show thinking"]'))
  expect(chosenFor('thinkingNotes')).toBe(true)
})

it('moves by arrows and by a letter', async () => {
  await open()
  const press = (key: string) =>
    act(async () => {
      document.activeElement?.dispatchEvent(
        new KeyboardEvent('keydown', { key, bubbles: true }),
      )
    })
  act(() => get('[data-effort-level="Medium"]').focus())
  await press('ArrowDown')
  expect(document.activeElement?.getAttribute('data-effort-level')).toBe('High')
  await press('e')
  expect(document.activeElement?.getAttribute('data-effort-level')).toBe(
    'Extra High',
  )
})

it('says so when there is nothing to choose, without an empty footer', async () => {
  await open([])
  expect(host.textContent).toContain('No effort levels')
  expect(host.querySelector('[role="radiogroup"]')).toBeNull()
})
