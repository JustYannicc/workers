// @vitest-environment jsdom

import { act, createRef, StrictMode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { SharedTerminal, type SharedTerminalHandle } from './SharedTerminal'
import {
  GhosttyTerminalSurface,
  type GhosttyTerminalSurfaceOptions,
} from './src/surface'
import { parseComputedColor } from './theme'

;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

/* jsdom has no canvas, so the surface is a stand-in here; src/surface.test.ts
   runs the real one with the real engine. */
interface FakeSurface {
  options: GhosttyTerminalSurfaceOptions
  write: ReturnType<typeof vi.fn>
  setSharedGrid: ReturnType<typeof vi.fn>
  focus: ReturnType<typeof vi.fn>
  dispose: ReturnType<typeof vi.fn>
  ready: () => Promise<void>
  fail: (error: Error) => Promise<void>
}

let surfaces: FakeSurface[]
let root: Root
let container: HTMLElement
const onError = vi.fn()
const onResize = vi.fn()

beforeEach(() => {
  surfaces = []
  vi.spyOn(GhosttyTerminalSurface, 'create').mockImplementation(
    (_mount, options) => {
      let resolve!: (surface: GhosttyTerminalSurface) => void
      let reject!: (error: Error) => void
      const started = new Promise<GhosttyTerminalSurface>((done, failed) => {
        resolve = done
        reject = failed
      })
      const surface = {
        options,
        write: vi.fn(),
        setSharedGrid: vi.fn(),
        focus: vi.fn(),
        dispose: vi.fn(),
        setTheme: vi.fn(),
        setFont: vi.fn(async () => {}),
        ready: () =>
          act(async () =>
            resolve(surface as unknown as GhosttyTerminalSurface),
          ),
        fail: (error: Error) => act(async () => reject(error)),
      }
      surfaces.push(surface)
      return started
    },
  )
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})

afterEach(() => {
  act(() => root.unmount())
  container.remove()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  onError.mockReset()
  onResize.mockReset()
})

function mount(strict = false): SharedTerminalHandle {
  const ref = createRef<SharedTerminalHandle>()
  const terminal = (
    <SharedTerminal ref={ref} onError={onError} onResize={onResize} />
  )
  act(() =>
    root.render(strict ? <StrictMode>{terminal}</StrictMode> : terminal),
  )
  if (!ref.current) throw new Error('no handle')
  return ref.current
}

describe('SharedTerminal', () => {
  it('keeps output, size and focus until the engine is there', async () => {
    const terminal = mount()
    // "é" split over two writes.
    terminal.write(new Uint8Array([0x61, 0xc3]))
    terminal.write(new Uint8Array([0xa9]))
    terminal.resize(80, 24)
    terminal.focus()
    await surfaces[0].ready()
    expect(surfaces[0].write.mock.calls.flat().join('')).toBe('aé')
    expect(surfaces[0].setSharedGrid).toHaveBeenCalledWith({
      cols: 80,
      rows: 24,
    })
    expect(surfaces[0].focus).toHaveBeenCalledOnce()
    terminal.write('later')
    expect(surfaces[0].write).toHaveBeenLastCalledWith('later')
  })

  it('sends typed text as UTF-8 and binary reports byte for byte', async () => {
    const terminal = mount()
    const sent: number[][] = []
    const stop = terminal.onData((data) => sent.push([...data]))
    await surfaces[0].ready()
    surfaces[0].options.onData('é')
    surfaces[0].options.onBinary('\u00e9')
    stop()
    surfaces[0].options.onData('x')
    expect(sent).toEqual([[0xc3, 0xa9], [0xe9]])
  })

  it('opens http and https links and no other scheme', async () => {
    const open = vi.spyOn(window, 'open').mockReturnValue(null)
    mount()
    const { canActivateLink, onLinkActivate } = surfaces[0].options
    const click = new MouseEvent('pointerup')
    for (const text of [
      'javascript:alert(1)',
      ' javascript:https://example.com',
      'java\tscript:alert(1)',
      'data:text/html,https://example.com',
      'file:///etc/passwd',
      'vscode://file/x',
      'mailto:a@example.com',
      '//example.com',
      'src/main.ts:3',
      'https://',
    ]) {
      expect(canActivateLink?.(text), text).toBe(false)
      onLinkActivate(text, click)
    }
    expect(open).not.toHaveBeenCalled()
    for (const text of ['http://example.com/', 'HTTPS://example.com/a?b#c']) {
      expect(canActivateLink?.(text)).toBe(true)
      expect(open).not.toHaveBeenCalled()
      onLinkActivate(text, click)
      expect(open).toHaveBeenCalledWith(
        new URL(text).href,
        '_blank',
        'noopener,noreferrer',
      )
      open.mockClear()
    }
  })

  it('refuses a failed download of the engine', async () => {
    mount()
    const { loadAsset } = surfaces[0].options
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('not found', { status: 404 })),
    )
    await expect(loadAsset('ghostty-vt.wasm')).rejects.toThrow(
      'Unable to load ghostty-vt.wasm (404)',
    )
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('ok')),
    )
    expect((await loadAsset('ghostty-write-pty.wasm')).byteLength).toBe(2)
  })

  it('tells the caller when the engine does not start', async () => {
    const terminal = mount()
    const error = new Error('no WebAssembly')
    await surfaces[0].fail(error)
    expect(onError).toHaveBeenCalledExactlyOnceWith(error)
    expect(() => terminal.write('dropped')).not.toThrow()
    expect(container.firstElementChild?.childElementCount).toBe(0)
  })

  it('ends a start that StrictMode overtook, and keeps one terminal', async () => {
    const terminal = mount(true)
    terminal.write('hello')
    expect(surfaces).toHaveLength(2)
    await surfaces[0].ready()
    await surfaces[1].ready()
    expect(surfaces[0].dispose).toHaveBeenCalledOnce()
    expect(surfaces[0].write).not.toHaveBeenCalled()
    expect(surfaces[1].write).toHaveBeenCalledWith('hello')
    expect(container.firstElementChild?.childElementCount).toBe(1)
  })

  it('is silent after dispose', async () => {
    const terminal = mount()
    const listener = vi.fn()
    terminal.onData(listener)
    await surfaces[0].ready()
    terminal.dispose()
    terminal.write('x')
    surfaces[0].options.onData('x')
    surfaces[0].options.onResize(1, 1)
    expect(surfaces[0].dispose).toHaveBeenCalledOnce()
    expect(surfaces[0].write).not.toHaveBeenCalled()
    expect(listener).not.toHaveBeenCalled()
    expect(onResize).not.toHaveBeenCalled()
  })
})

describe('parseComputedColor', () => {
  it('reads what browsers compute', () => {
    expect(parseComputedColor('rgb(26, 27, 30)')).toEqual({
      r: 26,
      g: 27,
      b: 30,
    })
    expect(parseComputedColor('color(srgb 1 0.5 -1e-7)')).toEqual({
      r: 255,
      g: 128,
      b: 0,
    })
    expect(parseComputedColor('oklch(1 0 0)')).toBeNull()
  })
})
