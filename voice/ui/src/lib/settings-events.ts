/**
 * `useSettingsChanged(host, onChange)` calls `onChange` whenever the worker
 * announces `voice::on-settings-changed`, received through `host.iii.on` +
 * `host.iii.observe` like the model progress, so an open page follows a
 * change made anywhere else.
 */

import type { Host } from '@iii-dev/console-ui'
import { useEffect, useId, useRef } from 'react'

const CHANGED_FN = 'iii::voice-ui::settings-changed'

export function useSettingsChanged(host: Host, onChange: (version: number) => void): void {
  const instance = useId().replace(/[^a-zA-Z0-9]/g, '')
  const latest = useRef(onChange)
  latest.current = onChange

  useEffect(() => {
    const localFn = `${CHANGED_FN}::${instance}`
    const offHandler = host.iii.on<{ version: number }>(localFn, (event) => latest.current(event.version))
    let offObserver: (() => void) | null = null
    try {
      offObserver = host.iii.observe('voice::on-settings-changed', `${localFn}::${host.iii.browserId}`)
    } catch {
      offObserver = null
    }
    return () => {
      offObserver?.()
      offHandler()
    }
  }, [host, instance])
}
