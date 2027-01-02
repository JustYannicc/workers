/**
 * Entry for the ios-simulator worker's console UI (src/ui.rs serves the
 * built dist/page.js as a `script` asset of `ade::ui::asset`, and
 * styles.css as a `style` asset).
 *
 * The page, the live preview and the chat card are `@iii-workers/device-ui`'s,
 * shared with the android and devices workers: it shows all their devices.
 * src/config.tsx is this worker's own configuration form.
 * src/words.ts supplies the words on the row of every simulator call.
 */

import type { Host } from '@iii-dev/console-ui'
import { registerScreenshots, serveDevices } from '@iii-workers/device-ui'
import { IosSimulatorConfigForm } from './src/config'
import type { FunctionCallRenderer } from '@iii-dev/console-ui'
import { simulatorRowSummary } from './src/words'

/** The words of every call. On its own: the renderer above keeps its card in
    sight, which is for screenshots alone. */
const wordsRenderer: FunctionCallRenderer = {
  id: 'ios-simulator/page.js#words',
  isMatch: (functionId) => functionId.startsWith('ios-simulator::'),
  tryRender: () => null,
  rowSummary: simulatorRowSummary,
}

export default function setup(host: Host) {
  registerScreenshots(host, 'ios-simulator')
  host.configForms.register('ios-simulator', IosSimulatorConfigForm)
  host.functionCalls.register(wordsRenderer)
  return serveDevices(host, 'ios-simulator')
}
