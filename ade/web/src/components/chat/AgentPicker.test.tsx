import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { AgentPicker } from './AgentPicker'
import {
  DEFAULT_SYSTEM_PROMPT_STATE,
  withAgentChoice,
} from './system-prompt-selection'

it('shows a saved agent before the directory opens', () => {
  const html = renderToStaticMarkup(
    <AgentPicker
      value={withAgentChoice(DEFAULT_SYSTEM_PROMPT_STATE, 'reviewer')}
      onChange={() => {}}
    />,
  )
  expect(html).toContain('role="combobox"')
  expect(html).toContain('reviewer')
  expect(html).not.toContain('role="listbox"')
})
