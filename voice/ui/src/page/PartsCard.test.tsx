import type { Host } from '@iii-dev/console-ui'
import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it, vi } from 'vitest'
import { PartsCard } from './PartsCard'

vi.mock('@iii-dev/console-ui', () => ({ ShadcnCard: 'div', Switch: 'button', StatusPanel: 'div' }))

it('keeps calls and spoken replies without offering a live talk', () => {
  const host = { iii: { call: vi.fn() } } as unknown as Host
  const parts = { dictation: true, read_aloud: true, voice_chat: true }
  const html = renderToStaticMarkup(<PartsCard host={host} parts={parts} onChanged={async () => {}} />)
  expect(html).toContain('Voice chat')
  expect(html).toContain('Calls and hearing answers')
  expect(html).not.toMatch(/talk|real.time|per minute/i)
  expect(host.iii.call).not.toHaveBeenCalled()
})
