import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { Checkbox } from './checkbox'
import { RadioGroup, RadioGroupItem } from './radio-group'
import { Switch } from './switch'

// Group-disabled controls also need the data attribute for their styling.
it.each([
  ['switch', <Switch key="s" disabled />],
  ['checkbox', <Checkbox key="c" disabled />],
  [
    'radio',
    <RadioGroup key="r">
      <RadioGroupItem value="a" disabled />
    </RadioGroup>,
  ],
])('a disabled %s looks disabled', (role, control) => {
  const [tag] =
    renderToStaticMarkup(control).match(
      new RegExp(`<\\w+[^>]*role="${role}"[^>]*>`),
    ) ?? []
  expect(tag).toMatch(/^<button/)
  expect(tag).toContain(' disabled=""')
  expect(tag).toContain('aria-disabled="true"')
  expect(tag).toContain('data-disabled=""')
  expect(tag).toMatch(/[" ]data-disabled:opacity-50[" ]/)
  expect(tag).not.toMatch(/[" ]disabled:/)
})
