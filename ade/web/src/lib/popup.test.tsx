// @vitest-environment jsdom
import { renderToString } from 'react-dom/server'
import { expect, it } from 'vitest'
import { Dialog, DialogContent } from '@/components/shadcn/dialog'
import {
  DropdownMenu,
  DropdownMenuContent,
} from '@/components/shadcn/dropdown-menu'
import { Popover, PopoverContent } from '@/components/shadcn/popover'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/shadcn/tooltip'
import { ExtensionScopeProvider } from './ui-scope'

it('renders triggers without any portals even when a document exists', () => {
  const html = renderToString(
    <ExtensionScopeProvider scope="server">
      <Dialog>
        <DialogContent>Closed dialog</DialogContent>
      </Dialog>
      <DropdownMenu>
        <DropdownMenuContent>Closed menu</DropdownMenuContent>
      </DropdownMenu>
      <Popover>
        <PopoverContent>Closed popover</PopoverContent>
      </Popover>
      <Tooltip>
        <TooltipTrigger>Hover</TooltipTrigger>
        <TooltipContent>Closed tooltip</TooltipContent>
      </Tooltip>
    </ExtensionScopeProvider>,
  )
  expect(html).toContain('Hover')
  expect(html).not.toContain('Closed')
  expect(html).not.toContain('role="tooltip"')
  expect(document.querySelector('[data-iii-ui="server"]')).toBeNull()
})
