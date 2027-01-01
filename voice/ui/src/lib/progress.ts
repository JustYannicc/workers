/**
 * `useModelProgress(host)` keeps the latest `voice::on-model-progress` event
 * per model id, received through `host.iii.on` + `host.iii.observe`, so any
 * section can show a download as it happens without polling.
 */

import type { Host } from '@iii-dev/console-ui'
import { useEffect, useState } from 'react'
import type { ModelProgressEvent } from './types'
import { onModelProgress } from './voice-events'

export type ProgressById = Readonly<Record<string, ModelProgressEvent>>

export function useModelProgress(host: Host, onDone?: (event: ModelProgressEvent) => void): ProgressById {
  const [progress, setProgress] = useState<ProgressById>({})

  useEffect(() => {
    try {
      return onModelProgress(host.iii, (event) => {
        setProgress((prev) => ({ ...prev, [event.id]: event }))
        if (event.done) onDone?.(event)
      })
    } catch {
      // The download can still finish without progress events.
    }
  }, [host.iii, onDone])

  return progress
}

export function percent(event: ModelProgressEvent | undefined): number | null {
  if (!event || event.done || event.total_bytes <= 0) return null
  return Math.max(0, Math.min(100, Math.round((event.received_bytes / event.total_bytes) * 100)))
}
