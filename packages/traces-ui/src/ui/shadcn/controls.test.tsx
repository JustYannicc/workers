import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { Button } from './button'

it('keeps a disabled trace action out of the tab order', () => {
  const html = renderToStaticMarkup(<Button disabled>Save</Button>)
  expect(html).toContain('data-slot="button"')
  expect(html).toContain(' disabled=""')
})
