/**
 * What a device worker's page script registers: the page, the live preview, and
 * the chat card for its screenshots.
 *
 * ios-simulator's page shows Android's devices too, so android has a page of
 * its own, with its own devices only, just while no ios-simulator does that.
 */

import type { Host } from '@iii-dev/console-ui'
import { DeviceApi, isMissingFunction, type WorkerId } from './lib/api'
import { whenWorkersChange } from './lib/arrivals'
import { DeviceOverlay } from './overlay/DeviceOverlay'
import { DevicesPage } from './page/DevicesPage'
import { screenshotRenderer } from './renderer'

export { WORKERS, type WorkerId } from './lib/api'

/**
 * The page and the live preview for the devices of `workers`, under the name of
 * the worker that serves them. Returns what takes both away again.
 */
export function registerDevices(host: Host, worker: WorkerId, title: string, workers: readonly WorkerId[]): () => void {
  const page = host.pages.register({
    id: worker,
    title,
    configurationId: worker,
    render: (props) => <DevicesPage host={host} title={title} shows={workers} {...props} />,
  })
  // A console without the overlays slot shows no preview; the page still
  // reaches the device.
  const overlay = host.overlays?.register({
    id: `${worker}-live`,
    render: () => <DeviceOverlay host={host} pageId={worker} shows={workers} />,
  })
  return () => {
    page()
    overlay?.()
  }
}

/** The chat card for the worker's screenshots: each worker's own, always. */
export function registerScreenshots(host: Host, worker: WorkerId): void {
  host.functionCalls.register(screenshotRenderer(worker))
}

/**
 * Whether an ios-simulator runs whose page shows Android's devices: one that
 * has `control`, which came with that page. `null` when it can't be told.
 */
async function iosShowsAndroid(host: Host): Promise<boolean | null> {
  try {
    // Gives back control this window never took: it changes nothing.
    await new DeviceApi(host.iii, 'ios-simulator', 'default').control('none', 0)
    return true
  } catch (err) {
    return isMissingFunction(err) ? false : null
  }
}

const ASK_AGAIN_MS = 5_000

/** android's page and preview, for as long as ios-simulator shows none of it. */
export function registerAndroidUnlessShown(host: Host, title: string): () => void {
  let registered: (() => void) | null = null
  let stopped = false
  let question = 0
  let again = 0

  const ask = async () => {
    const mine = ++question
    window.clearTimeout(again)
    const shown = await iosShowsAndroid(host)
    if (stopped || mine !== question) return
    if (shown === null) {
      again = window.setTimeout(() => void ask(), ASK_AGAIN_MS)
    } else if (shown) {
      registered?.()
      registered = null
    } else {
      registered ??= registerDevices(host, 'android', title, ['android'])
    }
  }
  const unfollow = whenWorkersChange(host, 'shown-elsewhere', () => void ask())
  void ask()
  return () => {
    stopped = true
    window.clearTimeout(again)
    unfollow()
    registered?.()
  }
}
