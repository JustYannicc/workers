/**
 * `useSettingsChanged(host, onChange)` calls `onChange` whenever the worker
 * announces `voice::on-settings-changed` (the speech settings) or
 * `voice::on-choice` (who listens or reads aloud, with the event), received
 * through `host.iii.on` + `host.iii.observe` like the model progress, so an
 * open page follows a change made anywhere else. The progress of a download
 * changes nothing yet and is left out. Returns true if observer setup threw.
 */

import type { Host } from '@iii-dev/console-ui'
import { useEffect, useRef, useState } from 'react'
import type { ChoiceEvent } from './choices'
import { onChoice, onSpeechSettings } from './voice-events'

export function useSettingsChanged(host: Host, onChange: (choice?: ChoiceEvent) => void, enabled = true, blocked = false): boolean {
  const [unavailable, setUnavailable] = useState(false)
  const latest = useRef(onChange)
  latest.current = onChange

  useEffect(() => {
    const reload = () => latest.current()
    // Catch up when the tab returns or the connection recovers.
    const visible = () => {
      if (document.visibilityState === 'visible') reload()
    }
    // The SDK delivers the initial state synchronously. The caller already
    // loads on mount, so only subsequent connections need a refresh.
    let subscribing = true
    const offConnection = host.iii.addConnectionStateListener((state) => {
      if (!subscribing && state === 'connected') reload()
    })
    subscribing = false
    // A disabled control cannot issue a request that detects a missed
    // event. Recheck on interaction, without polling an idle page.
    let nextCheck = 0
    const recover = () => {
      const now = Date.now()
      if (document.visibilityState !== 'visible' || now < nextCheck) return
      nextCheck = now + 30_000
      reload()
    }
    if (enabled && blocked) {
      window.addEventListener('focus', recover)
      document.addEventListener('pointerdown', recover, { capture: true })
      document.addEventListener('keydown', recover, { capture: true })
    }
    window.addEventListener('online', visible)
    document.addEventListener('visibilitychange', visible)
    const offs: Array<() => void> = []
    // Even hidden rows need a way back after chat controls are enabled.
    // Keep the browser lifecycle listeners but skip the engine observer.
    try {
      if (enabled) {
        offs.push(onSpeechSettings(host.iii, reload))
        offs.push(onChoice(host.iii, (event) => {
          if (event.state !== 'getting') latest.current(event)
        }))
      }
      setUnavailable(false)
    } catch {
      setUnavailable(true)
    }
    return () => {
      window.removeEventListener('focus', recover)
      document.removeEventListener('pointerdown', recover, { capture: true })
      document.removeEventListener('keydown', recover, { capture: true })
      window.removeEventListener('online', visible)
      document.removeEventListener('visibilitychange', visible)
      offConnection()
      for (const off of offs.reverse()) off()
    }
  }, [host, enabled, blocked])
  return enabled && unavailable
}
