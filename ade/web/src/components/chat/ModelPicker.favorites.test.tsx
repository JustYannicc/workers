// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { loadPinnedModels, savePinnedModels } from '@/lib/pinned-models'
import { loadLastModel } from '@/lib/storage'
import { ModelPicker } from './ModelPicker'

;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true
Element.prototype.scrollIntoView = () => {}

const options = Array.from({ length: 8 }, (_, n) => ({
  id: `openai::m${n + 1}`,
  label: `model ${n + 1}`,
}))
const providers = [
  {
    id: 'openai',
    display_name: 'OpenAI',
    supports_model_listing: true,
    configured: true,
    available: true,
  },
]

let host: HTMLDivElement
let root: Root
beforeEach(() => {
  localStorage.clear()
  savePinnedModels([])
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(() => {
  act(() => root.unmount())
  host.remove()
})

const star = (label: string) =>
  document.querySelector<HTMLButtonElement>(
    `button[data-model-star][aria-label*="${label} " i]`,
  )
const click = (button: HTMLElement | null) => {
  if (!button) throw new Error('button missing')
  return act(async () => button.click())
}

async function openPicker(harness?: string) {
  const onChange = vi.fn()
  await act(async () =>
    root.render(
      <TooltipProvider>
        <ModelPicker
          value="openai::m1"
          options={options}
          providers={providers}
          harness={harness}
          thinkingLevel="default"
          onChange={onChange}
          onThinkingLevelChange={() => {}}
          showRefresh={false}
        />
      </TooltipProvider>,
    ),
  )
  const trigger = host.querySelector<HTMLElement>(
    'button[aria-label^="model:"]',
  )
  await click(trigger)
  return onChange
}

describe('the star on a model row', () => {
  it('has no limit, picks nothing, and leaves the last model alone', async () => {
    const onChange = await openPicker()
    for (const option of options) await click(star(`Add ${option.label}`))
    expect(loadPinnedModels().map((entry) => entry.id)).toEqual(
      options.map((option) => option.id),
    )
    expect(onChange).not.toHaveBeenCalled()
    expect(localStorage.getItem('iii-chat-last-model')).toBeNull()
    // Nothing was started yet: the first favorite is where a new chat begins.
    expect(loadLastModel()).toBe('openai::m1')
    const lit = document.querySelectorAll('[data-model-star="on"]')
    expect(lit).toHaveLength(options.length)
  })

  it('takes the star away again, also from the favorites', async () => {
    savePinnedModels([
      { id: 'openai::m2', effort: 'default', harness: 'iii' },
      { id: 'openai::m3', effort: 'default', harness: 'iii' },
    ])
    await openPicker()
    await click(star('Remove model 2'))
    expect(loadPinnedModels().map((entry) => entry.id)).toEqual(['openai::m3'])
  })

  it('stars for the harness the picker is in', async () => {
    await openPicker('claude-code')
    await click(star('Add model 4'))
    expect(loadPinnedModels()).toEqual([
      { id: 'openai::m4', effort: 'default', harness: 'claude-code' },
    ])
  })
})

describe('the favorites tab', () => {
  it('keeps its rows while stars change in it, and follows after another tab', async () => {
    savePinnedModels(
      ['openai::m2', 'openai::m3'].map((id) => ({
        id,
        effort: 'default',
        harness: 'iii',
      })),
    )
    await openPicker()
    const rows = () =>
      [...document.querySelectorAll('[data-model-option]')].map((row) =>
        row.getAttribute('data-model-option'),
      )
    const tab = (id: string) =>
      click(document.querySelector<HTMLElement>(`[data-rail-tab="${id}"]`))
    await click(star('Remove model 2'))
    expect(rows()).toEqual(['openai::m2', 'openai::m3'])
    expect(star('Add model 2')).not.toBeNull()
    await tab('iii')
    await click(star('Add model 5'))
    await tab(':favorites')
    expect(rows()).toEqual(['openai::m3', 'openai::m5'])
  })
})
