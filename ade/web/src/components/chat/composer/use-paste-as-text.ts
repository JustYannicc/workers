import { useCallback, useEffect, useRef } from 'react'
import { isPasteAsText } from '@/lib/attachments/long-paste'

/**
 * Whether the paste being handled was asked for as text. A paste event
 * doesn't say which keys made it, so the last key press is remembered.
 */
export function usePasteAsText(): () => boolean {
  const asked = useRef(false)
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      asked.current = isPasteAsText(event)
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [])
  return useCallback(() => {
    const was = asked.current
    // The next paste can come from a menu, without a key.
    asked.current = false
    return was
  }, [])
}
