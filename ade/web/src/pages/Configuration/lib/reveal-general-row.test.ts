// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { GENERAL_LOADING, openGeneralSettingsRow } from './reveal-general-row'

const settings = vi.hoisted(() => ({ preload: vi.fn(async () => {}) }))
vi.mock('@/lib/screen-code', () => ({ settingsCode: settings }))

describe('openGeneralSettingsRow', () => {
  afterEach(() => {
    document.body.innerHTML = ''
    window.location.hash = ''
    vi.restoreAllMocks()
  })

  it('opens the General settings tab and scrolls to the first anchor that exists', async () => {
    const row = document.createElement('div')
    row.id = 'settings-general-allowlist'
    document.body.append(row)
    const scroll = vi.fn()
    row.scrollIntoView = scroll
    vi.spyOn(window, 'requestAnimationFrame').mockImplementation((cb) => {
      cb(0)
      return 0
    })

    openGeneralSettingsRow(['missing-row', 'settings-general-allowlist'])

    expect(window.location.hash).toBe('#/configuration')
    await vi.waitFor(() =>
      expect(scroll).toHaveBeenCalledWith(
        expect.objectContaining({ block: 'center' }),
      ),
    )
    expect(row.hasAttribute('data-search-flash')).toBe(true)
  })

  it('waits for a row whose page is still loading, but not for ever', async () => {
    vi.useFakeTimers()
    const appear = (id: string) => {
      const row = document.createElement('div')
      row.id = id
      row.scrollIntoView = vi.fn()
      document.body.append(row)
      vi.advanceTimersByTime(100)
      return row.scrollIntoView
    }
    // The search starts once the code of Settings is here.
    const open = async (id: string) => {
      openGeneralSettingsRow([id])
      await vi.advanceTimersByTimeAsync(0)
    }
    await open('slow-row')
    vi.advanceTimersByTime(3_000)
    expect(appear('slow-row')).toHaveBeenCalled()

    await open('first-row')
    await open('second-row')
    expect(appear('first-row')).not.toHaveBeenCalled()
    expect(appear('second-row')).toHaveBeenCalled()

    await open('late-row')
    vi.advanceTimersByTime(10_000)
    expect(appear('late-row')).not.toHaveBeenCalled()

    // The time runs only once the settings are there.
    const loading = document.createElement('div')
    loading.id = GENERAL_LOADING
    document.body.append(loading)
    await open('patient-row')
    vi.advanceTimersByTime(10_000)
    loading.remove()
    expect(appear('patient-row')).toHaveBeenCalled()
    await open('never-row')
    vi.advanceTimersByTime(10_000)
    expect(appear('never-row')).not.toHaveBeenCalled()
    vi.useRealTimers()
  })

  it('still finds the row when the code of Settings takes long', async () => {
    let arrive = () => {}
    settings.preload.mockReturnValueOnce(
      new Promise((resolve) => {
        arrive = resolve
      }),
    )
    const frames: FrameRequestCallback[] = []
    vi.spyOn(window, 'requestAnimationFrame').mockImplementation((cb) =>
      frames.push(cb),
    )
    const pass = (count: number) => {
      for (let i = 0; i < count; i += 1) frames.shift()?.(0)
    }

    openGeneralSettingsRow(['settings-general-allowlist'])
    pass(200)
    const row = document.createElement('div')
    row.id = 'settings-general-allowlist'
    row.scrollIntoView = vi.fn()
    document.body.append(row)
    arrive()
    await vi.waitFor(() => expect(frames).toHaveLength(1))
    pass(1)

    expect(row.scrollIntoView).toHaveBeenCalled()
  })
})
