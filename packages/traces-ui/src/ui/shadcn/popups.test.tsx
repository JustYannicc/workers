import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { TracesPagination } from '../../components/TracesPagination'
import { Dialog, DialogContent, DialogTitle, DialogTrigger } from './dialog'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from './dropdown-menu'
import { Popover, PopoverContent, PopoverTrigger } from './popover'
import { Tooltip, TooltipContent, TooltipTrigger } from './tooltip'

it('renders a closed dialog trigger without the panel', () => {
  const html = renderToStaticMarkup(
    <Dialog>
      <DialogTrigger>Rename</DialogTrigger>
      <DialogContent>
        <DialogTitle>New name</DialogTitle>
      </DialogContent>
    </Dialog>,
  )
  expect(html).toContain('aria-haspopup="dialog"')
  expect(html).not.toContain('New name')
})

it('keeps the filter input out of a closed popover', () => {
  const html = renderToStaticMarkup(
    <Popover>
      <PopoverTrigger>Group by</PopoverTrigger>
      <PopoverContent>
        <input aria-label="Filter" />
      </PopoverContent>
    </Popover>,
  )
  expect(html).toContain('Group by')
  expect(html).not.toContain('<input')
})

it('keeps tooltip copy out of a closed trace action', () => {
  const html = renderToStaticMarkup(
    <Tooltip>
      <TooltipTrigger aria-label="Copy">Copy</TooltipTrigger>
      <TooltipContent>Copy span id</TooltipContent>
    </Tooltip>,
  )
  expect(html).toContain('aria-label="Copy"')
  expect(html).not.toContain('Copy span id')
})

it('shows the page size label before the select opens', () => {
  const html = renderToStaticMarkup(
    <TracesPagination
      currentPage={1}
      totalPages={2}
      totalItems={35}
      pageSize={25}
      onPageChange={() => {}}
      onPageSizeChange={() => {}}
    />,
  )
  expect(html).toContain('25 per page')
  expect(html).toContain('role="combobox"')
})

it('offers a menu trigger without showing closed actions', () => {
  const html = renderToStaticMarkup(
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger openOnHover delay={120}>
        Filter
      </DropdownMenuTrigger>
      <DropdownMenuContent>
        <DropdownMenuItem>Clear</DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>,
  )
  expect(html).toContain('aria-haspopup="menu"')
  expect(html).not.toContain('Clear')
})
