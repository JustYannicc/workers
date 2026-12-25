import {
  type RefObject,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { flushSync } from 'react-dom'
import { useStableCallback } from '@/hooks/use-stable-callback'
import { isSendEvent, loadSendKey } from '@/lib/send-key'
import { COMPOSER_TYPING_IDLE_MS } from './composerTypingGuard'
import { isAnswerBox } from './question-keys'
import type { ComposerTypingGuard } from './useComposerTypingGuard'

/** How long a send is ignored after a question closed and the message came
 *  back: the second Enter of a double press would send it half written. */
const LANDED_MS = 500
/** Who wrote at their message this lately may type on without looking. */
const WROTE_MS = 10_000

const CLOSED = 'The question closed. Press Enter again to send your message.'
const CAME =
  'This question came while you were writing. Press Enter again to answer it.'

/** Holds the message back after a question closed, for a moment. When it
 *  closed elsewhere, also for as long as the person still types: they mean the
 *  question, and Enter would send the message. */
function useLanded(
  questionId: string | null,
  { typingFor }: ComposerTypingGuard,
  /** The person answered or closed the last question here. */
  closedHere: () => boolean,
): [landed: boolean, letGo: () => void] {
  const [previous, setPrevious] = useState(questionId)
  const [landed, setLanded] = useState(false)
  if (previous !== questionId) {
    setPrevious(questionId)
    setLanded(questionId === null)
  }
  useEffect(() => {
    if (!landed) return
    const here = closedHere()
    let timer = setTimeout(function check() {
      const left = here ? 0 : typingFor()
      if (left > 0) timer = setTimeout(check, left)
      else setLanded(false)
    }, LANDED_MS)
    return () => clearTimeout(timer)
  }, [landed, typingFor, closedHere])
  return [landed, useCallback(() => setLanded(false), [])]
}

/**
 * Keeps Enter to what the person can see it do, when the box under their hands
 * has just changed:
 * - One held down since a question was open sends that answer, and not the next
 *   one or the message that came back.
 * - Somebody who was writing a message when the question came, and types on
 *   without a pause, still means the message. The first Enter then sends
 *   nothing and says so. So does one from before the question was on screen.
 * - The same for a message that came back because the question closed elsewhere.
 */
export function useSendAfterChange({
  questionId,
  chatRef,
  guard,
  closedHere,
  hasMessage,
}: {
  questionId: string | null
  chatRef: RefObject<HTMLElement | null>
  guard: ComposerTypingGuard
  closedHere: () => boolean
  /** An unsent message steps aside for the question. */
  hasMessage: () => boolean
}): { landed: boolean; hint: string | null } {
  const [landed, letGo] = useLanded(questionId, guard, closedHere)
  const [hint, setHint] = useState<string | null>(null)
  const pressedOnQuestion = useRef(false)
  const shownAt = useRef(0)
  const lastKeyAt = useRef(Number.NEGATIVE_INFINITY)
  /** Whether what is typed was begun as a message. */
  const typesOn = useRef(false)
  /** The last Enter was refused, with the reason. */
  const told = useRef(false)
  const before = useRef(questionId)
  const waits = useStableCallback(hasMessage)
  useLayoutEffect(() => {
    const now = performance.now()
    typesOn.current =
      before.current === null &&
      questionId !== null &&
      now - lastKeyAt.current < WROTE_MS &&
      waits()
    before.current = questionId
    shownAt.current = now
    told.current = false
    setHint(null)
  }, [questionId, waits])

  const onKeyDown = useStableCallback((event: KeyboardEvent) => {
    if (!isAnswerBox(event.target, chatRef.current)) return
    const at = event.timeStamp
    const since = at - Math.max(lastKeyAt.current, shownAt.current)
    if (since >= COMPOSER_TYPING_IDLE_MS) typesOn.current = false
    lastKeyAt.current = at
    if (!isSendEvent(loadSendKey(), event)) {
      told.current = false
      return
    }
    if (!event.repeat) pressedOnQuestion.current = questionId !== null
    const stop = () => {
      event.preventDefault()
      event.stopImmediatePropagation()
    }
    if (event.repeat) {
      if (pressedOnQuestion.current) stop()
    } else if (questionId === null) {
      // The box itself holds it back while `landed`.
      if (!landed || closedHere()) return
      if (told.current && at - shownAt.current >= LANDED_MS) {
        // Before the box hears of this very key.
        flushSync(letGo)
        return
      }
      told.current = true
      setHint(CLOSED)
    } else if (at < shownAt.current || typesOn.current) {
      typesOn.current = false
      setHint(CAME)
      stop()
    } else setHint(null)
  })
  useLayoutEffect(() => {
    window.addEventListener('keydown', onKeyDown, true)
    return () => window.removeEventListener('keydown', onKeyDown, true)
  }, [onKeyDown])
  return { landed, hint }
}
