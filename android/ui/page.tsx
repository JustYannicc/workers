/**
 * Entry for the android worker's console UI (src/ui.rs serves the built
 * dist/page.js as a `script` asset of `ade::ui::asset`, and styles.css as a
 * `style` asset).
 *
 * The page is `@iii-workers/device-ui`'s, shared with ios-simulator. While that
 * worker runs, its page shows Android's devices too, and this one stays away.
 */

import type { Host } from '@iii-dev/console-ui'
import { registerAndroidUnlessShown, registerScreenshots } from '@iii-workers/device-ui'

export default function setup(host: Host) {
  registerScreenshots(host, 'android')
  return registerAndroidUnlessShown(host, 'Android emulators')
}
