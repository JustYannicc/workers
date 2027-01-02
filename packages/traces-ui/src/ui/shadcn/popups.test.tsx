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
