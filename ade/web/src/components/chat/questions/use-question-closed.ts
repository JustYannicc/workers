import {
  type RefObject,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { useStableCallback } from '@/hooks/use-stable-callback'
import { isSendEvent, loadSendKey } from '@/lib/send-key'
import { isAnswerBox } from './question-keys'
import type { ComposerTypingGuard } from './useComposerTypingGuard'

/** How long a send is ignored after a question closed and the message came
 *  back: the second Enter of a double press would send it half written. */
const LANDED_MS = 500

/** True after a question closed, for a moment. When it closed elsewhere, also
 *  for as long as the person still types: they mean the question, and Enter
 *  would send the message. */
export function useLanded(
  questionId: string | null,
  { typingFor }: ComposerTypingGuard,
  /** The person answered or closed the last question here. */
  closedHere: () => boolean,
): boolean {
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
  return landed
}

/** A send key held down since a question was open sends that answer, and not
 *  the next one or the message that came back. One pressed before the question
 *  was on screen (the page was stuck) was for the message, and sends nothing. */
export function useSendKeyLetGo(
  questionId: string | null,
  chatRef: RefObject<HTMLElement | null>,
): void {
  const pressedOnQuestion = useRef(false)
  const shownAt = useRef(0)
  useLayoutEffect(() => {
    if (questionId !== null) shownAt.current = performance.now()
  }, [questionId])
  const onKeyDown = useStableCallback((event: KeyboardEvent) => {
    if (!isSendEvent(loadSendKey(), event)) return
    if (!isAnswerBox(event.target, chatRef.current)) return
    const early = questionId !== null && event.timeStamp < shownAt.current
    if (!event.repeat) pressedOnQuestion.current = questionId !== null
    if (early || (event.repeat && pressedOnQuestion.current)) {
      event.preventDefault()
      event.stopImmediatePropagation()
    }
  })
  useLayoutEffect(() => {
    window.addEventListener('keydown', onKeyDown, true)
    return () => window.removeEventListener('keydown', onKeyDown, true)
  }, [onKeyDown])
}
