// First: scope storage to this tab's engine before any module reads it.
import './boot-engine'
import * as Icons from '@iii-workers/icons'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import * as React from 'react'
import { StrictMode } from 'react'
import * as JsxRuntime from 'react/jsx-runtime'
import * as ReactDOM from 'react-dom'
import * as ReactDOMClient from 'react-dom/client'
import { createRoot } from 'react-dom/client'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { ToastProvider } from '@/components/ui/Toast'
import { ConsoleDateTime } from '@/hooks/use-console-date-time'
import {
  normalizeLegacyControlPlaneHash,
  replaceHash,
  routeFromHash,
} from '@/hooks/use-hash-route'
import { repaintTheme } from '@/hooks/use-theme'
import { startAppearance } from '@/lib/appearance-prefs'
import { installBroadcastMode } from '@/lib/broadcast/install'
import { bootShell, followAddresses } from '@/lib/app-shell'
import { ConsoleOwnKeys } from '@/hooks/use-own-keys'
import { sideChatsLeftByClosedTabs } from '@/lib/chat-aside'
import { startChatPicture } from '@/lib/chat-picture/chat-picture'
import { followMessageLinks } from '@/lib/chat-link'
import { buildConsoleApi } from '@/lib/console-api'
import { installRandomUUIDPolyfill } from '@/lib/crypto-polyfill'
import { keepPageOnFollowedLinks } from '@/lib/follow-link'
import { followDiffColors } from '@/lib/diff-colors'
import { onceSaved, onEngineReturned } from '@/lib/engine-return'
import { getIiiClient } from '@/lib/iii-client'
import { startOwnCss } from '@/lib/own-css/own-css'
import { installRefreshTurn } from '@/lib/refresh-turn'
import { registerServiceWorker } from '@/lib/register-service-worker'
import { reloadOnStaleChunk } from '@/lib/reload-on-stale-chunk'
import { settingsCode } from '@/lib/screen-code'
import { initTelemetry } from '@/lib/telemetry'
import { subscribeThemes } from '@/lib/theme/library'
import { setUiAssetsStatus } from '@/lib/ui-slots'
import { windowIdentity } from '@/lib/window-id'
import { App } from './App'
import './index.css'
import { Standalone } from './Standalone'

// Back-fills crypto.randomUUID on insecure origins (http://<LAN-IP>) —
// iii-browser-sdk ≤ 0.21.6 calls it bare on every invocation. The module
// also self-installs on import (which biome sorts before './App', the
// SDK-bearing graph); this explicit call is the tree-shake-proof anchor
// (main.test.ts guards both). Runs before the injectable-UI boot below —
// getIiiClient() is exactly the SDK path that needs it.
installRandomUUIDPolyfill()

// Ahead of every guard for unsaved work, so it can keep them quiet.
keepPageOnFollowedLinks()
// This device's theme, contrast, chat width and panel speed, before anything
// renders.
startAppearance(repaintTheme)
startOwnCss()
subscribeThemes(repaintTheme)
startChatPicture()

// Refresh buttons everywhere (console and worker pages) turn when pressed.
installRefreshTurn()

// Every diff and its counters, worker pages' too, in the person's colours.
followDiffColors()

// Counts this tab as an open ADE from the start, whatever page it shows:
// side chats end once every tab is closed (see the function).
void sideChatsLeftByClosedTabs()

// The same for the window's id: a tab made from this one while nothing had
// asked for it would find the entry of a page that is gone.
windowIdentity()

/**
 * Injectable-UI boot contract: the global goes up before anything else can
 * run, so the `/vendor/*` shims (resolved through the static import map in
 * index.html) can re-export the console's own React instance to injected
 * scripts. `api` fills in once the shared engine client resolves, `Lucide`
 * once its file is here; injected modules are only ever imported by the
 * loader, which starts after both — so they never observe either missing.
 */
const bootGlobal: NonNullable<Window['__III_CONSOLE__']> = {
  React,
  ReactDOM,
  ReactDOMClient,
  JsxRuntime,
  // The icon set (packages/icons, Iconly Bold), so `@iii-workers/icons`
  // stays external in worker builds (/vendor/icons.js).
  Icons,
  Lucide: null,
  api: null,
}
window.__III_CONSOLE__ = bootGlobal

// The app renders before the asynchronous engine bootstrap settles. Mark the
// injected-UI slots as loading synchronously so configuration editors do not
// mistake a not-yet-registered override for a genuinely absent one.
setUiAssetsStatus('loading')
// /vendor/lucide-react.js, for worker pages built outside this repo (the
// starter templates) or released before it had icons of its own. The app
// itself has no use for it and does not wait. Should it fail to load, those
// pages do too, and no others.
const lucide = import('lucide-react').catch((err) => {
  console.error('[iii-ui] lucide-react could not be loaded', err)
  return null
})
const injectableUiRuntime = getIiiClient().then(async (client) => {
  const api = buildConsoleApi(client)
  bootGlobal.Lucide = await lucide
  bootGlobal.api = api
  Object.freeze(bootGlobal)
  return { client, api }
})
void injectableUiRuntime.catch((err) => {
  setUiAssetsStatus('unavailable')
  console.error('[iii-ui] loader not started — engine client failed', err)
})

const favicon =
  document.querySelector<HTMLLinkElement>('link[rel="icon"]') ??
  document.createElement('link')
favicon.rel = 'icon'
favicon.type = 'image/svg+xml'
favicon.href = new URL('./icons/icon.svg', document.baseURI).href
if (!favicon.isConnected) document.head.appendChild(favicon)
registerServiceWorker()
reloadOnStaleChunk()
void initTelemetry()

// Before the first render: a reload in broadcast mode never shows a detail.
installBroadcastMode()

const root = document.getElementById('root')
if (!root) throw new Error('missing #root container')

// `#/worker/<scope>` and `#/traces` boot the standalone shell — one surface,
// no workspace — instead of the app, and `#/chat/<id>` the app around one
// chat. They never share a document: crossing a line by hash reloads into the
// other. Settings are the one hash every shell owns (`#/configuration…` opens
// the overlay in place).
const migratedHash = normalizeLegacyControlPlaneHash(window.location.hash)
if (migratedHash) replaceHash(migratedHash)
const shell = bootShell(window.location.hash)
followAddresses(shell)
followMessageLinks()
const Root = shell === 'standalone' ? Standalone : App

// Agentation's annotation toolbar, in dev builds only (the import is dropped
// from production). Annotations sync to the agentation MCP server on 4747
// when one runs; without it the toolbar still copies its notes.
const DevAgentation = import.meta.env.DEV
  ? React.lazy(() =>
      import('agentation').then(({ Agentation }) => ({
        default: () => (
          <Agentation endpoint="http://localhost:4747" appName="ADE" />
        ),
      })),
    )
  : null

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      refetchOnWindowFocus: false,
      retry: 1,
      staleTime: 1_000,
    },
  },
})

// What the queries hold may be old after a break in the connection.
const readQueriesAgain = () => void queryClient.invalidateQueries()
onEngineReturned(() => onceSaved(readQueriesAgain))

// Settings cover the window: a page loaded on them waits for their code, or it
// would show the workspace first. Not a top-level await: their code imports
// from the main script, so each would wait for the other.
const opening =
  routeFromHash(window.location.hash) === 'configuration'
    ? settingsCode.preload()
    : Promise.resolve()
void opening.then(() =>
  createRoot(root).render(
    <StrictMode>
      <QueryClientProvider client={queryClient}>
        <ConsoleDateTime />
        <ConsoleOwnKeys />
        <TooltipProvider>
          <ToastProvider>
            <Root injectableUiRuntime={injectableUiRuntime} />
          </ToastProvider>
          {DevAgentation ? (
            <React.Suspense fallback={null}>
              <DevAgentation />
            </React.Suspense>
          ) : null}
        </TooltipProvider>
      </QueryClientProvider>
    </StrictMode>,
  ),
)
