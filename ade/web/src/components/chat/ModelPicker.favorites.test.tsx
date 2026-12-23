// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { loadPinnedModels, savePinnedModels } from '@/lib/pinned-models'
import { loadLastModel } from '@/lib/storage'
import { ModelPicker, ModelPickerPanel } from './ModelPicker'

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
    expect(document.querySelectorAll('[data-model-row^="fav:"]')).toHaveLength(
      options.length,
    )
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

describe('the phone list', () => {
  it('stars a model and shows it above the catalog', async () => {
    const onChange = vi.fn()
    await act(async () =>
      root.render(
        <TooltipProvider>
          <ModelPickerPanel
            value="openai::m1"
            options={options}
            providers={providers}
            thinkingLevel="default"
            onChange={onChange}
            onThinkingLevelChange={() => {}}
          />
        </TooltipProvider>,
      ),
    )
    expect(host.querySelector('[data-model-favorites]')).toBeNull()
    await click(star('Add model 5'))
    const favorite = host.querySelector<HTMLElement>(
      '[data-model-favorites] [data-model-option="openai::m5"]',
    )
    await click(favorite)
    expect(onChange).toHaveBeenCalledWith('openai::m5', 'default')
    // Two rows of one model are two elements with two ids.
    const ids = [...host.querySelectorAll('[data-model-option]')].map(
      (row) => row.id,
    )
    expect(new Set(ids).size).toBe(ids.length)
  })
})
