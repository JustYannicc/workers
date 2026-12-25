import { useEffect, useRef, useState } from 'react'
import { type RegistryList, searchRegistry } from '@/lib/backend/acp-registry'
import { errText } from '@/lib/errors'

const DEBOUNCE_MS = 300

/**
 * T3 Code's registry search: it follows the typing after a moment, keeps the
 * last rows while it reads, and reads again on Enter. Not `enabled`: nobody
 * sees the list, so nothing is asked.
 */
export function useRegistrySearch(enabled: boolean) {
  const [query, setQuery] = useState('')
  const [asked, setAsked] = useState({ words: '', again: 0 })
  const [list, setList] = useState<RegistryList | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [pending, setPending] = useState(true)
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)

  useEffect(() => {
    if (!enabled) return
    let over = false
    setPending(true)
    searchRegistry(asked.words).then(
      (answer) => {
        if (over) return
        setList(answer)
        setError(null)
        setPending(false)
      },
      (failure) => {
        if (over) return
        setError(errText(failure))
        setPending(false)
      },
    )
    return () => {
      over = true
    }
  }, [asked, enabled])
  useEffect(() => () => clearTimeout(timer.current), [])

  const ask = (words: string) =>
    setAsked((last) => ({ words: words.trim(), again: last.again + 1 }))
  return {
    query,
    list,
    error,
    pending,
    type: (text: string) => {
      setQuery(text)
      clearTimeout(timer.current)
      timer.current = setTimeout(() => ask(text), DEBOUNCE_MS)
    },
    submit: () => {
      clearTimeout(timer.current)
      ask(query)
    },
  }
}
