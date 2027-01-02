import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { Button } from './button'
import { Input } from './input'
import { Tabs, TabsContent, TabsList, TabsTrigger } from './tabs'
import { Toggle } from './toggle'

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

it('styles the active tab and renders the matching trace panel', () => {
  const html = renderToStaticMarkup(
    <Tabs defaultValue="info">
      <TabsList aria-label="Details">
        <TabsTrigger value="info">Info</TabsTrigger>
        <TabsTrigger value="raw">Raw</TabsTrigger>
      </TabsList>
      <TabsContent value="info">Trace details</TabsContent>
      <TabsContent value="raw">Trace JSON</TabsContent>
    </Tabs>,
  )
  expect(html).toContain('data-slot="tabs-trigger"')
  expect(html).toContain('data-active=""')
  expect(html).toContain('Trace details')
  expect(html).not.toContain('Trace JSON')
})

it('marks pressed trace toggles', () => {
  expect(renderToStaticMarkup(<Toggle pressed>Follow</Toggle>)).toContain(
    'aria-pressed="true"',
  )
})
