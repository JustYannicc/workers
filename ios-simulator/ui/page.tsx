/**
 * Entry for the ios-simulator worker's console UI (src/ui.rs serves the
 * built dist/page.js as a `script` asset of `ade::ui::asset`, and
 * styles.css as a `style` asset).
 *
 * The page, the live preview and the chat card are `@iii-workers/device-ui`'s,
 * shared with the android worker: the page shows both workers' devices.
 * src/config.tsx is this worker's own configuration form.
 */

import type { Host } from '@iii-dev/console-ui'
import { registerDevices, registerScreenshots, WORKERS } from '@iii-workers/device-ui'
import { IosSimulatorConfigForm } from './src/config'

export default function setup(host: Host) {
  registerDevices(host, 'ios-simulator', 'Simulators', WORKERS)
  registerScreenshots(host, 'ios-simulator')
  host.configForms.register('ios-simulator', IosSimulatorConfigForm)
}
