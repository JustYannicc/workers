import { beforeEach, describe, expect, it } from 'vitest'
import {
  bringBrowserOverlayToFront,
  browserOverlaySessions,
  browserPageShows,
  hideBrowserOverlay,
  resetBrowserOverlayStore,
  showBrowserOverlay,
  subscribeBrowserOverlay,
} from './overlay-store'

describe('browser overlay store', () => {
  beforeEach(() => resetBrowserOverlayStore())

  it('stacks started sessions with the latest in front and notifies once per change', () => {
    let notified = 0
    const off = subscribeBrowserOverlay(() => {
      notified += 1
    })
    showBrowserOverlay('s1')
    showBrowserOverlay('s1')
    showBrowserOverlay('s2')
    expect(browserOverlaySessions()).toEqual(['s1', 's2'])
    expect(notified).toBe(2)
    off()
  })

  it('brings a picked card to the front and ignores unknown ids', () => {
    showBrowserOverlay('s1')
    showBrowserOverlay('s2')
    showBrowserOverlay('s3')
    bringBrowserOverlayToFront('s1')
    expect(browserOverlaySessions()).toEqual(['s2', 's3', 's1'])
    bringBrowserOverlayToFront('nope')
    expect(browserOverlaySessions()).toEqual(['s2', 's3', 's1'])
  })

  it('hiding removes the card and ignores ids not on the deck', () => {
    showBrowserOverlay('s1')
    showBrowserOverlay('s2')
    hideBrowserOverlay('s2')
    expect(browserOverlaySessions()).toEqual(['s1'])
    let notified = 0
    const off = subscribeBrowserOverlay(() => {
      notified += 1
    })
    hideBrowserOverlay('nope')
    expect(notified).toBe(0)
    off()
  })

  it('no card floats while a browser page is on screen, whatever opened it', () => {
    showBrowserOverlay('s1')
    showBrowserOverlay('s2')
    const close = browserPageShows('s1')
    expect(browserOverlaySessions()).toEqual([])
    showBrowserOverlay('s3')
    expect(browserOverlaySessions()).toEqual([])
    // The page showed s1: only the tabs nobody looked at are left.
    close()
    expect(browserOverlaySessions()).toEqual(['s2', 's3'])
  })

  it('a tab the page shows gets no card, however late its start event arrives', () => {
    const close = browserPageShows('s1')
    showBrowserOverlay('s1')
    close()
    expect(browserOverlaySessions()).toEqual([])
  })

  it('cards stay away until the last of several pages is gone', () => {
    showBrowserOverlay('s1')
    const first = browserPageShows(null)
    const second = browserPageShows('s2')
    first()
    first()
    expect(browserOverlaySessions()).toEqual([])
    second()
    expect(browserOverlaySessions()).toEqual(['s1'])
  })
})
