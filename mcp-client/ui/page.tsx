/**
 * Entry for the mcp-client worker's injected console UI, compiled by esbuild
 * (react + @iii-dev/console-ui external) into dist/page.js and served over an
 * `ade::ui::asset` script observer (see src/ui.rs); ../styles.css ships as
 * its own `style` asset, mcp-client/styles.css.
 */

import type { Host } from '@iii-dev/console-ui'
import { pageFromModule } from '@iii-dev/console-ui/page-from-module'
import { Plug } from '@iii-workers/icons'
import { createApi } from './src/api'
import { SignIn } from './src/SignIn'
import { registerSignInCalls } from './src/SignInCall'

export default function setup(host: Host) {
  // The chat already needs these before the first visit to the page.
  const shared = { createApi, SignIn }
  const Page = pageFromModule<typeof import('./page-body')>(host, 'mcp-client/page-body.js', {
    title: 'MCP client',
    icon: <Plug size={16} />,
    description: 'Tools from MCP servers, registered as iii functions',
  })
  host.pages.register({
    id: 'mcp-client-servers',
    title: 'MCP client',
    resumable: true,
    render: (props) => <Page {...props} shared={shared} />,
  })
  return registerSignInCalls(host)
}
