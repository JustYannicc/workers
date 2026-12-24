import { useEffect, useState } from 'react'
import { useKnownChatCapabilities } from '@/lib/chat-capabilities'
import { engineIsHere } from '@/lib/engines'
import { getIiiClient } from '@/lib/iii-client'
import { requestPanelOpen } from '@/lib/panel-context'

/** Where an address of the engine's computer can be opened from here. */
export interface ServerBrowsers {
  /** iii's browser, which runs beside the engine. */
  iii: boolean
  /** The person's own: only on the engine's computer is `localhost` its. */
  own: boolean
}

export function useServerBrowsers(): ServerBrowsers {
  const { browser: iii } = useKnownChatCapabilities()
  const [own, setOwn] = useState(false)
  useEffect(() => {
    let over = false
    getIiiClient()
      .then(({ connection }) => {
        if (!over && connection) setOwn(engineIsHere(connection))
      })
      .catch(() => {})
    return () => {
      over = true
    }
  }, [])
  return { iii, own }
}

/** Open `url` in a new tab of iii's browser, beside the chat. */
export async function openInIiiBrowser(url: string): Promise<void> {
  const client = await getIiiClient()
  const { session_id } = await client.call<{ session_id: string }>(
    'browser::sessions::start',
    // The page shows it, so no preview of it floats up as well.
    { url, preview: false },
  )
  requestPanelOpen({ pageId: 'browser', context: { sessionId: session_id } })
}
