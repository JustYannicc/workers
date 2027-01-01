/**
 * The `voice-mic` session chip: the mic button in the chat header, used only
 * on consoles that predate the composer toolbar slot. Click toggles
 * listening, holding past 400 ms is push-to-talk; the transcript lands in
 * the composer via `host.chat.compose` (a trailing space, never
 * auto-submitted), or on the clipboard when that helper is absent. The chip
 * renders nothing until `voice::doctor` confirms the worker is present.
 */

import type { Host, SessionChipProps, SessionChipRegistration } from '@iii-dev/console-ui'
import { useEffect, useState } from 'react'
import { doctor } from '../lib/client'
import { type DictationController, useDictation } from '../lib/dictation'
import type { DictationKeys } from '../keys'
import { DictationNotice, MicHelp } from '../lib/mic-help'
import { MicButton, useMicPointer } from '../lib/mic'

const PARTIAL_MAX_CHARS = 48

export function createVoiceSessionChip(host: Host, controller: DictationController, keys: DictationKeys): SessionChipRegistration {
  function VoiceMicChip(_props: SessionChipProps) {
    const [available, setAvailable] = useState(false)
    const { state: { silence } } = useDictation(controller)
    const finish = (text: string) => void keys.finish(text)
    const pointer = useMicPointer(controller, finish)

    useEffect(() => {
      let cancelled = false
      doctor(host.iii)
        .then(() => {
          if (!cancelled) setAvailable(true)
        })
        .catch(() => {
          if (!cancelled) setAvailable(false)
        })
      return () => {
        cancelled = true
      }
    }, [])

    if (!available) return null

    return (
      <span className="voice-chip-root">
        <MicButton pointer={pointer} className="voice-chip-btn" />
        {!pointer.listening && pointer.errorFlash ? (
          <span className="voice-chip-error">{pointer.errorFlash}</span>
        ) : null}
        {pointer.listening && silence ? <span className="voice-chip-error">{silence}</span> : null}
        {host.overlays ? null : <><MicHelp host={host} controller={controller} /><DictationNotice controller={controller} onText={finish} onInsert={keys.insertHeard} /></>}
      </span>
    )
  }

  return { id: 'voice-mic', render: VoiceMicChip }
}
