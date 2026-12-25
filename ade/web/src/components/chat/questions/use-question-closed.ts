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

/** True after a question closed, for a moment and for as long as the person
 *  still types: they mean the question, and Enter would send the message. */
export function useLanded(
  questionId: string | null,
  { typingFor }: ComposerTypingGuard,
): boolean {
  const [previous, setPrevious] = useState(questionId)
  const [landed, setLanded] = useState(false)
  if (previous !== questionId) {
    setPrevious(questionId)
    setLanded(questionId === null)
  }
  useEffect(() => {
    if (!landed) return
    let timer = setTimeout(function check() {
      const left = typingFor()
      if (left > 0) timer = setTimeout(check, left)
      else setLanded(false)
    }, LANDED_MS)
    return () => clearTimeout(timer)
  }, [landed, typingFor])
  return landed
}

/** A send key held down since a question was open sends that answer, and not
 *  the next one or the message that came back. */
export function useSendKeyLetGo(
  questionId: string | null,
  chatRef: RefObject<HTMLElement | null>,
): void {
  const pressedOnQuestion = useRef(false)
  const onKeyDown = useStableCallback((event: KeyboardEvent) => {
    if (!isSendEvent(loadSendKey(), event)) return
    if (!isAnswerBox(event.target, chatRef.current)) return
    if (!event.repeat) pressedOnQuestion.current = questionId !== null
    else if (pressedOnQuestion.current) {
      event.preventDefault()
      event.stopImmediatePropagation()
    }
  })
  useLayoutEffect(() => {
    window.addEventListener('keydown', onKeyDown, true)
    return () => window.removeEventListener('keydown', onKeyDown, true)
  }, [onKeyDown])
}
