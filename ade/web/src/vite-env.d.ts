/// <reference types="vite/client" />

interface ImportMetaEnv {
  /**
   * Override the engine WebSocket URL used by `iii-client.ts`. Defaults to
   * `wss://${window.location.host}/ws` (HTTPS) or the `ws://` variant,
   * which lets dev hit the Vite `/ws` proxy and prod reach the `ade`
   * worker (or any reverse proxy) forwarding `/ws` to the engine. Set
   * this for direct, non-proxied connections (e.g.
   * `wss://engine.example.com/ws`).
   */
  readonly VITE_ENGINE_WS_URL?: string
  /** `on`: a message says a file's place in its words (`lib/attachments/marks`). */
  readonly VITE_ADE_ATTACHMENT_MARKS?: string
}

interface ImportMeta {
  readonly env: ImportMetaEnv
}
