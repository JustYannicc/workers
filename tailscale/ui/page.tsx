import type { Host, PageRenderProps } from '@iii-dev/console-ui'
import { TailscaleConfigForm } from './src/configuration/index'
import { TailscalePage } from './src/page/index'

export default function setup(host: Host) {
  host.pages.register({
    id: 'tailscale',
    title: 'Tailscale',
    configurationId: 'tailscale',
    render: (props: PageRenderProps) => <TailscalePage host={host} {...props} />,
  })

  // The worker's settings: its egress routes, where an exit node is chosen, and every other
  // setting. The only form this worker registers, under its configuration's form family.
  host.configForms.register('tailscale', (props) => <TailscaleConfigForm {...props} iii={host.iii} />, { layout: 'contained' })

  host.commands?.register('tailscale', [
    {
      id: 'open',
      title: 'Open Tailscale',
      detail: 'Share the Console over your tailnet with a link and QR code',
      keywords: ['remote', 'mobile', 'phone', 'serve', 'funnel', 'qr'],
      run: () => host.panels?.open({ pageId: 'tailscale', context: {} }),
    },
  ])
}
