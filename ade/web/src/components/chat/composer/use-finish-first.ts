import { useCallback, useLayoutEffect, useMemo, useRef } from 'react'
import type { ComposerSending } from '@/types/injectable-ui'
import type { SendWay } from './host'

/**
 * The person's own send, which first lets an action in the message box write
 * its last words into the draft: a dictation belongs to the message it was
 * spoken for. `submit` sends the draft as it stands.
 */
export function useFinishFirst(
  submit: (way?: SendWay) => void,
  sessionId: string | undefined,
): {
  /** For the actions drawn in this composer (`ComposerSendingContext`). */
  sending: ComposerSending
  /** What Enter and the Send button call. */
  send: (way?: SendWay) => void
} {
  const finishFirst = useRef<(() => Promise<boolean>) | null>(null)
  const finishing = useRef(false)
  const mounted = useRef(false)
  useLayoutEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])
  // The words come later: by then these are the ones of the last render.
  const submitRef = useRef(submit)
  submitRef.current = submit
  const openSession = useRef(sessionId)
  openSession.current = sessionId

  const send = useCallback((way?: SendWay) => {
    // The words of the send before this one are still on their way.
    if (finishing.current) return
    const finish = finishFirst.current
    if (!finish) {
      submitRef.current(way)
      return
    }
    finishFirst.current = null
    finishing.current = true
    const session = openSession.current
    void finish()
      .catch(() => false)
      .then((done) =>
        // The editor takes the words in before this runs.
        setTimeout(() => {
          finishing.current = false
          // Left meanwhile: the words are in the stored draft by now, and the
          // one this composer still has is without them.
          if (!mounted.current || openSession.current !== session) return
          if (done) submitRef.current(way)
        }, 0),
      )
  }, [])

  const sending = useMemo<ComposerSending>(
    () => ({
      send: () => send(),
      finishFirst(finish) {
        finishFirst.current = finish
        return () => {
          if (finishFirst.current === finish) finishFirst.current = null
        }
      },
    }),
    [send],
  )
  return { sending, send }
}
