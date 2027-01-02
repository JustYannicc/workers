import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { Button } from './button'
import { Input } from './input'

it('keeps a disabled trace action out of the tab order', () => {
  const html = renderToStaticMarkup(<Button disabled>Save</Button>)
  expect(html).toContain('data-slot="button"')
  expect(html).toContain(' disabled=""')
})

it('keeps a numeric filter value on its native input', () => {
  const html = renderToStaticMarkup(<Input type="number" defaultValue={0} />)
  expect(html).toContain('data-slot="input"')
  expect(html).toContain('value="0"')
})
