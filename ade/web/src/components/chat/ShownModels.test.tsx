// @vitest-environment jsdom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { expect, it, vi } from 'vitest'
import { loadHiddenModels } from '@/lib/hidden-models'
import { ShownModels } from './ShownModels'

vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)

it('hides one model or all of a provider, and leaves the others alone', async () => {
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  localStorage.setItem(
    'iii-chat-hidden-models',
    JSON.stringify({ iii: ['b::1'], codex: ['a::1'], broken: 7 }),
  )
  await act(async () =>
    root.render(
      <ShownModels
        harness="iii"
        options={[
          { id: 'a::1', label: 'One' },
          { id: 'a::2', label: 'Two' },
        ]}
      />,
    ),
  )
  const hidden = () => loadHiddenModels()
  const click = (selector: string) =>
    act(async () => host.querySelector<HTMLElement>(selector)?.click())
  const all = () => host.querySelector<HTMLElement>('button')
  expect(host.textContent).toContain('2 of 2')
  await click('li:nth-child(2) [role="switch"]')
  expect(hidden()).toEqual({ iii: ['b::1', 'a::2'], codex: ['a::1'] })
  expect(host.textContent).toContain('1 of 2')
  await act(async () => all()?.click())
  expect(hidden().iii).toEqual(['b::1', 'a::1', 'a::2'])
  expect(all()?.textContent).toBe('Show all')
  await act(async () => all()?.click())
  expect(hidden().iii).toEqual(['b::1'])
  await act(async () => root.unmount())
  host.remove()
})
