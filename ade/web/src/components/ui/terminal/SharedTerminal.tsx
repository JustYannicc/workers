import {
  type CSSProperties,
  type Ref,
  useEffect,
  useImperativeHandle,
  useRef,
  useState,
} from 'react'
import { useTheme } from '@/hooks/use-theme'
import { cn } from '@/lib/utils'
import { isTerminalUrl } from './src/links'
import type { GhosttyAssetLoader } from './src/runtime'
import { GhosttyTerminalSurface } from './src/surface'
import { readTerminalTheme } from './theme'

/* Vite only sees an asset when its path is written out in `new URL`. */
const ENGINE_URLS: Record<Parameters<GhosttyAssetLoader>[0], URL> = {
  'ghostty-vt.wasm': new URL('./vendor/ghostty-vt.wasm', import.meta.url),
  'ghostty-write-pty.wasm': new URL(
    './vendor/ghostty-write-pty.wasm',
    import.meta.url,
  ),
}

/** Fetches a part of the engine. A failed response throws: its body is an
    error page, which would fail later as broken WebAssembly. */
const loadAsset: GhosttyAssetLoader = async (name) => {
  const response = await fetch(ENGINE_URLS[name])
  if (!response.ok) {
    throw new Error(`Unable to load ${name} (${response.status})`)
  }
  return response.arrayBuffer()
}

/**
 * The address a terminal link may open, or null. The text comes from whatever
 * runs in the terminal, and an OSC 8 link can carry any scheme behind any
 * label, so only http and https pass. T3 is looser: its surface hands every
 * link to the app, which also opens files and `file:` addresses.
 */
function openableLink(text: string): string | null {
  if (!isTerminalUrl(text) || !URL.canParse(text)) return null
  const { protocol, href } = new URL(text)
  return protocol === 'http:' || protocol === 'https:' ? href : null
}

function binaryStringToBytes(data: string): Uint8Array {
  return Uint8Array.from(data, (unit) => unit.charCodeAt(0))
}

export interface SharedTerminalHandle {
  /** Output for the screen. Kept until the engine has loaded. */
  write(data: Uint8Array | string): void
  /**
   * The size the PTY really has, which can lag behind `onResize` or be
   * smaller when somebody else shares it. The terminal draws that grid, never
   * more than fits. Without a call it draws all that fits.
   */
  resize(cols: number, rows: number): void
  focus(): void
  /** Ends the terminal for good; unmounting does the same. */
  dispose(): void
  /**
   * Bytes for the PTY: what the user types or pastes, and the terminal's own
   * answers to the program's queries. Returns the unsubscribe function.
   */
  onData(listener: (data: Uint8Array) => void): () => void
}

interface SharedTerminalProps {
  ref?: Ref<SharedTerminalHandle>
  /** The grid that fits, once it has settled: resize the PTY to it. */
  onResize?: (cols: number, rows: number) => void
  /** The engine did not start (no WebAssembly, a failed download): the caller
      shows something else in its place. */
  onError: (error: unknown) => void
  fontSize?: number
  /** Layout, or another background and text colour: the terminal paints with
      this element's own. */
  className?: string
}

/** What the surface's scrollbar is drawn with: a grey that shows on a dark and
    on a light terminal. */
const SCROLLBAR = {
  '--app-scrollbar-width': '6px',
  '--app-scrollbar-thumb': 'var(--color-ink-faint)',
  '--app-scrollbar-thumb-hover': 'var(--color-ink-faint)',
} as CSSProperties

/**
 * The one terminal of the console and the worker pages, on the Ghostty engine.
 * It fills its parent.
 *
 * Load it with `import('@/components/ui/terminal')` when a terminal is first
 * shown, never statically from a module that is always loaded: it brings the
 * engine with it. The WebAssembly itself is fetched on the first mount.
 *
 * The clipboard is never read, neither here nor in the surface (T3's reads it
 * on the paste shortcut) nor for a program that asks with OSC 52. Copying a
 * selection and the browser's own paste event are the user's actions.
 */
export function SharedTerminal({
  ref,
  onResize,
  onError,
  fontSize,
  className,
}: SharedTerminalProps) {
  const [theme] = useTheme()
  const mountRef = useRef<HTMLDivElement>(null)
  const [surface, setSurface] = useState<GhosttyTerminalSurface | null>(null)
  const surfaceRef = useRef<GhosttyTerminalSurface | null>(null)
  const teardownRef = useRef<(() => void) | null>(null)
  const disposedRef = useRef(false)
  const listenersRef = useRef(new Set<(data: Uint8Array) => void>())
  // What was asked for before the engine was there.
  const pendingRef = useRef({
    output: [] as string[],
    grid: null as { cols: number; rows: number } | null,
    focus: false,
  })
  // A character can be split over two writes.
  const decoderRef = useRef<TextDecoder | null>(null)

  const latestRef = useRef({ onResize, onError, fontSize })
  useEffect(() => {
    latestRef.current = { onResize, onError, fontSize }
  })

  useImperativeHandle(
    ref,
    () => ({
      write(data) {
        if (disposedRef.current) return
        decoderRef.current ??= new TextDecoder()
        const text =
          typeof data === 'string'
            ? data
            : decoderRef.current.decode(data, { stream: true })
        if (surfaceRef.current) surfaceRef.current.write(text)
        else pendingRef.current.output.push(text)
      },
      resize(cols, rows) {
        pendingRef.current.grid = { cols, rows }
        surfaceRef.current?.setSharedGrid({ cols, rows })
      },
      focus() {
        if (surfaceRef.current) surfaceRef.current.focus()
        else pendingRef.current.focus = true
      },
      dispose() {
        disposedRef.current = true
        pendingRef.current.output = []
        listenersRef.current.clear()
        teardownRef.current?.()
      },
      onData(listener) {
        listenersRef.current.add(listener)
        return () => listenersRef.current.delete(listener)
      },
    }),
    [],
  )

  useEffect(() => {
    const mount = mountRef.current
    if (!mount || disposedRef.current) return
    // Its own element per run: a start that was overtaken clears only its own.
    const host = document.createElement('div')
    host.className = 'relative size-full'
    mount.append(host)
    let ended = false

    const send = (data: Uint8Array) => {
      if (ended) return
      for (const listener of listenersRef.current) listener(data)
    }
    const sendText = (data: string) => send(new TextEncoder().encode(data))

    const teardown = () => {
      if (ended) return
      ended = true
      surfaceRef.current?.dispose()
      surfaceRef.current = null
      host.remove()
    }
    teardownRef.current = teardown

    GhosttyTerminalSurface.create(host, {
      loadAsset,
      theme: readTerminalTheme(mount),
      font: {
        family: getComputedStyle(mount).fontFamily,
        size: latestRef.current.fontSize,
      },
      onData: sendText,
      onReply: sendText,
      onBinary: (data) => send(binaryStringToBytes(data)),
      onResize: (cols, rows) => {
        if (!ended) latestRef.current.onResize?.(cols, rows)
      },
      onSelectionChange: () => {},
      beforeKey: () => true,
      // The surface calls `onLinkActivate` only when a click or tap ends on the
      // link it began on; hovering and output never do. Both are checked, so
      // that a link that may not open does not look like one either.
      canActivateLink: (text) => openableLink(text) !== null,
      onLinkActivate: (text) => {
        const href = openableLink(text)
        if (href) window.open(href, '_blank', 'noopener,noreferrer')
      },
    }).then(
      (created) => {
        if (ended) {
          created.dispose()
          return
        }
        const pending = pendingRef.current
        surfaceRef.current = created
        created.setSharedGrid(pending.grid)
        for (const text of pending.output.splice(0)) created.write(text)
        if (pending.focus) created.focus()
        pending.focus = false
        setSurface(created)
      },
      (error: unknown) => {
        if (ended) return
        teardown()
        // Nothing will show it any more, so nothing more is kept.
        disposedRef.current = true
        pendingRef.current.output = []
        latestRef.current.onError(error)
      },
    )
    return teardown
  }, [])

  // biome-ignore lint/correctness/useExhaustiveDependencies: the theme and the class decide the colours that are read from the element.
  useEffect(() => {
    if (mountRef.current) {
      surface?.setTheme(readTerminalTheme(mountRef.current))
    }
  }, [surface, theme, className])

  useEffect(() => {
    if (!mountRef.current) return
    const family = getComputedStyle(mountRef.current).fontFamily
    void surface?.setFont({ family, size: fontSize })
  }, [surface, fontSize])

  return (
    <div
      ref={mountRef}
      style={SCROLLBAR}
      className={cn(
        // The page's own background and text, so the terminal follows the app
        // theme (`readTerminalTheme` reads these off the element); a caller
        // that wants another terminal colour overrides with `className`.
        'size-full min-h-0 overflow-hidden bg-bg font-mono text-ink',
        className,
      )}
    />
  )
}
