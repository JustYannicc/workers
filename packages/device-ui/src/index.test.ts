import type { Host } from '@iii-dev/console-ui'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

vi.mock('./overlay/DeviceOverlay', () => ({ DeviceOverlay: () => null }))
vi.mock('./page/DevicesPage', () => ({ DevicesPage: () => null }))
vi.mock('./renderer', () => ({ screenshotRenderer: () => ({}) }))

const { registerAndroidUnlessShown } = await import('./index')

const missing = () => Object.assign(new Error('function_not_found'), { code: 'function_not_found' })

/** A console whose engine answers `ios()` for ios-simulator's control. */
function console_(ios: () => unknown) {
  const pages = new Set<string>()
  const overlays = new Set<string>()
  const slot = (set: Set<string>) => ({
    register: ({ id }: { id: string }) => {
      set.add(id)
      return () => void set.delete(id)
    },
  })
  let changed = () => {}
  const host = {
    pages: slot(pages),
    overlays: slot(overlays),
    iii: {
      browserId: 'b1',
      call: async () => ios(),
      on: (_: string, handler: () => void) => {
        changed = handler
        return () => {
          changed = () => {}
        }
      },
      observe: () => () => {},
    },
  } as unknown as Host
  return { host, pages, overlays, functionsChanged: () => changed() }
}

describe('android’s own page', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    vi.stubGlobal('window', globalThis)
  })
  afterEach(() => {
    vi.useRealTimers()
    vi.unstubAllGlobals()
  })

  it('is there only while no ios-simulator shows Android, and leaves nothing behind', async () => {
    let ios: () => unknown = () => {
      throw missing()
    }
    const { host, pages, overlays, functionsChanged } = console_(() => ios())
    const stop = registerAndroidUnlessShown(host, 'Android emulators')
    await vi.advanceTimersByTimeAsync(0)
    expect([...pages, ...overlays]).toEqual(['android', 'android-live'])

    // ios-simulator connects after it, and goes again.
    ios = () => ({})
    functionsChanged()
    await vi.advanceTimersByTimeAsync(500)
    expect([...pages, ...overlays]).toEqual([])
    ios = () => {
      throw missing()
    }
    functionsChanged()
    await vi.advanceTimersByTimeAsync(500)
    expect([...pages]).toEqual(['android'])

    stop()
    expect([...pages, ...overlays]).toEqual([])
  })

  it('waits when it can’t be told, instead of showing everything twice', async () => {
    let ios: () => unknown = () => {
      throw new Error('timed out')
    }
    const { host, pages } = console_(() => ios())
    const stop = registerAndroidUnlessShown(host, 'Android emulators')
    await vi.advanceTimersByTimeAsync(0)
    expect(pages.size).toBe(0)
    ios = () => {
      throw missing()
    }
    await vi.advanceTimersByTimeAsync(5_000)
    expect([...pages]).toEqual(['android'])
    stop()
  })

  it('registers nothing after its script was unloaded', async () => {
    const { host, pages } = console_(() => {
      throw missing()
    })
    registerAndroidUnlessShown(host, 'Android emulators')()
    await vi.advanceTimersByTimeAsync(10_000)
    expect(pages.size).toBe(0)
  })
})
