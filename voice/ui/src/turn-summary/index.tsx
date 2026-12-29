/**
 * Read the last assistant reply in this browser, never on the worker's host.
 * The row only shows when `tts.chat_controls` is on (off by default: most
 * people dictate far more than they listen, and the composer footer is
 * theirs) or this person has new answers read by themselves; the voice page
 * keeps read-aloud regardless. The word that is heard
 * lights up in the chat, and a click on another word reads on from there
 * (`../read`).
 */

import type { Host, SessionTurnSummaryProps, SessionTurnSummaryRegistration } from '@iii-dev/console-ui'
import { errorMessage } from '@iii-dev/console-ui/format'
import { Volume2 } from '@iii-workers/icons'
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { doctor } from '../lib/client'
import type { PlaybackState } from '../lib/playback'
import { onPassedOn, takeTurn } from '../lib/one-reader'
import { readingSettings, readParts, useReadingSettings } from '../lib/reading-settings'
import { useSettingsChanged } from '../lib/settings-events'
import { readingRoute } from '../lib/reading-route'
import type { DoctorResponse } from '../lib/types'
import { fetchSpokenReply, selectedChatText, subscribeAutoReplies, type SpokenReply } from '../lib/voice-chat'
import { replyId } from '../read/reader'
import type { Reading } from '../read/reading'
import { entryElements, isChatSeen, selectionPlace } from '../read/shown'
import { maySpeak } from '../lib/while-on'

const IDLE: PlaybackState = { phase: 'idle' }
/** A chat goes behind another one in its pane without a word to this row. */
const LOOK_MS = 400

export function createVoiceTurnSummary(host: Host, reading: Reading): SessionTurnSummaryRegistration {
  const { playback, reader } = reading

  function VoiceTurnSummary({ sessionId, isStreaming }: SessionTurnSummaryProps) {
    // Hidden until the worker says otherwise. Workers before 0.2 do not
    // report the flag; they always showed the row.
    const [report, setReport] = useState<DoctorResponse | null>(null)
    // The row stays when one of them is switched: the other one's reading goes on.
    const { voice_chat: voiceChat, read_aloud: readAloud } = useSyncExternalStore(reading.subscribeParts, reading.getParts, reading.getParts)
    const state = useSyncExternalStore(playback.subscribe, playback.getState, playback.getState)
    // One reading for the whole page: this row shows the one of its chat.
    const now = reader.now()
    const speakState = now?.session === sessionId ? state : IDLE
    const failed = speakState.phase === 'error'
    const asks = useRef(0)
    const refresh = useCallback(() => {
      const request = ++asks.current
      void doctor(host.iii)
        .then((next) => {
          if (request === asks.current) setReport(next)
        })
        .catch(() => {
          // Keep the last report. The worker still checks every request.
        })
    }, [])
    useEffect(() => {
      refresh()
      return () => { asks.current++ }
    }, [refresh])
    useEffect(() => { if (failed) refresh() }, [failed, refresh])
    const [lastReply, setLastReply] = useState<SpokenReply | null>(null)
    const [selected, setSelected] = useState('')
    // What was pressed for this chat; until then the person's setting holds.
    const [press, setPress] = useState<{ session: string; to: 'on' | 'off' } | null>(null)
    const pressed = press?.session === sessionId ? press.to : null
    const setPressed = useCallback(
      (to: 'on' | 'off' | null) => setPress(to && { session: sessionId, to }),
      [sessionId],
    )
    const [autoError, setAutoError] = useState<string | null>(null)
    const route = report && readingRoute(report.tts)
    const voice = report !== null && maySpeak(report) && route?.canSpeak === true
    const byItself = useReadingSettings().auto && voice && voiceChat
    const shown = report !== null && (report.chat_controls !== false || byItself)
    // Where the text goes: a session never follows it to somewhere else by itself.
    const presetsRead = (route?.presetLanguages ?? 0) > 0
    const via = `${route?.engineIsLocal ? 'local' : report?.tts.backend}${presetsRead ? ' after presets' : ''}`
    const chatProblem = report?.chat_problem ?? (route?.state === 'off' ? 'Reading is off.' : undefined)
    const way = report && !chatProblem
      ? JSON.stringify([via, report.worker_instance, via === 'local' ? null : report.tts_revision, report.chat_router_provider]) : null
    const [seen, setSeen] = useState(false)
    useEffect(() => {
      if (!byItself) return
      const look = () => setSeen(isChatSeen(sessionId))
      look()
      const timer = window.setInterval(look, LOOK_MS)
      return () => window.clearInterval(timer)
    }, [byItself, sessionId])
    // Something else is read. What was switched on by hand is over then; the setting waits for its end.
    const taken = reading.taken(sessionId)
    const willing = shown && voiceChat && !taken && (pressed ? pressed === 'on' : byItself && seen)
    const began = useRef<string | null>(null)
    const moved = willing && began.current !== null && began.current !== way
    useEffect(() => {
      if (!willing) began.current = null
      else began.current ??= way
    }, [willing, way])
    useEffect(() => {
      if (!moved) return
      setPressed('off')
      reading.leave(sessionId)
    }, [moved])
    const wanted = willing && way !== null && !moved
    useEffect(() => { if (taken && pressed === 'on') setPressed(null) }, [taken, pressed, setPressed])
    const stops = useRef(reading.stopsOf(sessionId))
    const stopped = reading.stopsOf(sessionId) !== stops.current
    useEffect(() => {
      if (!stopped) return
      stops.current = reading.stopsOf(sessionId)
      setPressed('off')
    }, [stopped])

    // This chat is to be silent, in every pane.
    const latest = useRef({ sessionId, silent: false })
    latest.current = { sessionId, silent: taken || stopped || moved || pressed === 'off' }

    const [turn, setTurn] = useState(false)
    const byHand = pressed === 'on'
    useEffect(() => {
      if (!wanted) return
      const take = () => takeTurn(sessionId, byHand, () => setTurn(true), () => {
        setTurn(false)
        setPressed(null)
      })
      let release = take()
      // The place that read this chat may be gone by now.
      const again = () => {
        if (byHand || turnRef.current) return
        release()
        release = take()
      }
      window.addEventListener('focus', again)
      const passedOn = onPassedOn(sessionId, again)
      return () => {
        window.removeEventListener('focus', again)
        passedOn()
        // Another pane goes on with the chat when this one goes, or shows another.
        release(latest.current.sessionId !== sessionId || !latest.current.silent)
        setTurn(false)
      }
    }, [wanted, byHand, sessionId, setPressed])
    const turnRef = useRef(turn)
    turnRef.current = turn
    const autoRead = wanted && !stopped && turn
    // A refresh must neither resubscribe mid-reply nor silently take a local
    // session to a provider. Each queued chunk keeps its route checks.
    const streamReport = useRef<DoctorResponse | null>(null)
    useEffect(() => { streamReport.current = autoRead ? report : null }, [autoRead, report])
    useSettingsChanged(host, (choice) => {
      // A new choice can redirect speech. Stop before refreshing the report.
      if (choice?.for === 'reading' && choice.state === 'chosen' && autoRead && via !== 'local') {
        streamReport.current = null
        setPressed('off')
        setAutoError('The voice choice changed. Turn Voice chat on again to go on.')
        reading.leave(sessionId)
      }
      refresh()
    }, shown, route?.canSpeak === false || !!chatProblem)
    const replyRef = useRef(lastReply)
    replyRef.current = lastReply
    const hasReply = lastReply !== null

    useEffect(() => {
      setSelected('')
      stops.current = reading.stopsOf(sessionId)
      setPressed(null)
      setAutoError(null)
      setLastReply(null)
      const update = () => setSelected(selectedChatText(window.getSelection(), sessionId))
      document.addEventListener('selectionchange', update)
      return () => document.removeEventListener('selectionchange', update)
    }, [sessionId, setPressed])

    useEffect(() => {
      if (!autoRead) return
      // For a whole answer: what was read of it can't be taken back by a switch.
      let parts = readParts(readingSettings())
      try {
        const end = subscribeAutoReplies(host.iii, sessionId, {
          initialReplyId: replyRef.current?.id,
          readReply: (turnId) => fetchSpokenReply(host.iii, sessionId, turnId),
          onStarted: () => {
            parts = readParts(readingSettings())
            // Only what is read here: another chat may be heard meanwhile.
            reading.leave(sessionId)
          },
          streaming: {
            prepare: (text, complete) => reading.prepare(text, complete, parts),
            onText: (id, text, limit) => reader.grow({ id, session: sessionId, elements: () => entryElements(sessionId, id), code: parts.code, asked: false, route: streamReport.current ?? undefined }, text, limit),
            onChunk: (text) => { if (streamReport.current) reader.next(text) },
          },
          onReply: setLastReply,
          onError: (error) => { setAutoError(errorMessage(error)); setPressed('off'); reading.leave(sessionId) },
        })
        return () => {
          end()
          // Behind another chat, or read somewhere else now.
          reading.leave(sessionId)
        }
      } catch (error) {
        setAutoError(errorMessage(error))
      }
    }, [sessionId, autoRead, setPressed])

    useEffect(() => {
      if (isStreaming) return
      let cancelled = false
      fetchSpokenReply(host.iii, sessionId)
        .then((text) => {
          if (!cancelled) setLastReply(text)
        })
        .catch(() => {
          if (!cancelled) setLastReply(null)
        })
      return () => {
        cancelled = true
      }
    }, [sessionId, isStreaming])

    // Never freeze availability from a mount-time doctor snapshot. Each
    // explicit attempt is validated by voice::speak against the current config
    // and installed models; failures remain actionable and the buttons retryable.

    // A voice chat ends with its chat, once no pane shows it any more.
    useEffect(() => reading.enter(sessionId), [sessionId])

    // Surface autoplay policy failures and stop automatic retries until the user opts in again.
    // Switching it off ends the reading, and with it what the player says of the error: that is kept here.
    useEffect(() => {
      if (speakState.phase !== 'error') return
      if (now && !now.asked) setAutoError(speakState.message)
      setPressed('off')
    }, [speakState.phase])

    const onToggle = () => {
      setAutoError(null)
      setPressed(on ? 'off' : 'on')
      if (on) reading.silence(sessionId)
      else reader.stop()
      stops.current = reading.stopsOf(sessionId)
    }
    const onReadAloud = () => {
      setAutoError(null)
      if (!lastReply) return
      const { id, text } = lastReply
      void reader.readMessage({ id: replyId(id, text), session: sessionId, elements: () => entryElements(sessionId, id), code: readingSettings().code, asked: true, route: report ?? undefined }, text)
    }
    const onReadSelection = () => {
      setAutoError(null)
      const place = selectionPlace(window.getSelection()) ?? { id: 'selection', elements: () => [] }
      void reader.readText({ ...place, session: sessionId, asked: true, route: report ?? undefined }, selected)
    }

    // The player above has pause and stop then.
    const busy = speakState.phase !== 'idle' && speakState.phase !== 'error'

    const on = wanted && !stopped && (turn || byHand)

    if (!shown || !report) return null
    return (
      <div className="voice-turn-summary">
        {route?.engineIsLocal && presetsRead ? (
          <span className="voice-sub">Language presets can send chat text to a speech provider even with a local engine.</span>
        ) : report.tts.backend === 'router' || report.tts.backend === 'openai' ? (
          <span className="voice-sub">Reading sends chat text to a speech provider.</span>
        ) : null}
        {chatProblem ? <span className="voice-sub">{chatProblem}</span>
          : report.chat_router_provider ? <span className="voice-sub">Voice chat provider: {report.chat_router_provider}</span> : null}
        {voiceChat ? <button type="button" className="voice-turn-action" aria-pressed={on}
          title={chatProblem ?? 'Read replies as they arrive.'}
          disabled={!!chatProblem}
          onClick={onToggle}>
          <Volume2 size={16} />
          {on ? 'Voice chat on' : 'Voice chat'}
        </button> : null}
        {readAloud && selected && !busy ? <button type="button" className="voice-turn-action"
          onMouseDown={(event) => event.preventDefault()}
          onClick={onReadSelection}
          title={`Read only the selected passage (${selected.length} characters)`}>
          <Volume2 size={16} />Read selection
        </button> : null}
        {busy || !readAloud ? null : <button
          type="button"
          className="voice-turn-action"
          disabled={!hasReply || isStreaming}
          title="Read the last reply aloud; uses the current voice configuration"
          aria-label="Read aloud"
          onClick={onReadAloud}
        >
          <Volume2 size={16} />
          <span>Read aloud</span>
        </button>}
        {autoError ? <span className="voice-turn-error" role="alert">{autoError}</span> : null}
        {on ? <span className="voice-sub">Reading new text as it arrives, in short phrases.</span> : null}
        {speakState.phase === 'error' && !autoError ? <span className="voice-turn-error">{speakState.message}</span> : null}
      </div>
    )
  }

  return { id: 'voice-read-aloud', render: VoiceTurnSummary }
}
