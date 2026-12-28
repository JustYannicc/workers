import { type RefObject, useCallback, useEffect, useRef } from 'react'
import type { ComposerSendHost } from './host'

/**
 * Tells what the person sent themselves, with Enter or the button, from what
 * the page sent or put into the box. Both message boxes use it.
 */
export function useSentByHand(
  shellRef: RefObject<HTMLElement | null>,
  /** Nothing is written: what comes next can be the page's. A change that
   *  leaves only blanks tells it by `placed`. */
  empty: boolean,
  onSentByHand: ComposerSendHost['onSentByHand'],
) {
  /** Whether the person wrote in this box, or the page alone put words there. */
  const typed = useRef(false)
  const byHand = useRef(false)
  useEffect(() => {
    const box = shellRef.current
    if (!box) return
    const wrote = (event: Event) => {
      const kind = event instanceof InputEvent ? event.inputType : 'paste'
      if (/^(paste|insert(?!Paragraph|LineBreak))/.test(kind))
        typed.current = true
    }
    box.addEventListener('beforeinput', wrote, true)
    box.addEventListener('paste', wrote, true)
    return () => {
      box.removeEventListener('beforeinput', wrote, true)
      box.removeEventListener('paste', wrote, true)
    }
  }, [shellRef])
  useEffect(() => {
    if (empty) typed.current = false
  }, [empty])

  return {
    /** Around a send that is the person's own hand. */
    hand: useCallback((send: () => void) => {
      byHand.current = true
      try {
        send()
      } finally {
        byHand.current = false
      }
    }, []),
    /** Nothing the person wrote is there any more. */
    placed: useCallback(() => {
      typed.current = false
    }, []),
    /** A message goes out now. */
    sent: useCallback(
      (text: string, withFiles: boolean) => {
        if (byHand.current && text)
          onSentByHand?.({ text, typed: typed.current, withFiles })
        typed.current = false
      },
      [onSentByHand],
    ),
  }
}
