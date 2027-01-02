import { Popover, PopoverTrigger, PopoverContent } from './popover'
import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { Dialog, DialogTrigger, DialogContent, DialogTitle } from './dialog'

it('renders a closed dialog trigger without the panel', () => {
  const html = renderToStaticMarkup(
    <Dialog>
      <DialogTrigger>Rename</DialogTrigger>
      <DialogContent><DialogTitle>New name</DialogTitle></DialogContent>
    </Dialog>,
  )
  expect(html).toContain('aria-haspopup="dialog"')
  expect(html).not.toContain('New name')
})

it('keeps the filter input out of a closed popover', () => {
  const html = renderToStaticMarkup(
    <Popover>
      <PopoverTrigger>Group by</PopoverTrigger>
      <PopoverContent><input aria-label="Filter" /></PopoverContent>
    </Popover>,
  )
  expect(html).toContain('Group by')
  expect(html).not.toContain('<input')
})
