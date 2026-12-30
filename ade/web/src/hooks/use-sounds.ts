import { errorCode, errorMessage } from '@iii-dev/console-ui/format'
import { useEffect, useSyncExternalStore } from 'react'
import { getDefaultBackend } from '@/lib/backend'
import { subscribeObserved } from '@/lib/observe-events'
import {
  getSounds,
  isSoundConfiguration,
  parseSoundChoice,
  readSounds,
  SOUND_SETTINGS,
  type SoundEntries,
  subscribeSounds,
} from '@/lib/sounds'
import {
  getConfiguration,
  getConfigurationSchema,
  setConfiguration,
} from '@/pages/Configuration/tabs/WorkersTab/api'

export const soundEntries: SoundEntries = {
  read: async (id) => {
    // The demo has no engine, so nobody can have chosen anything.
    if (getDefaultBackend().id !== 'real') return null
    try {
      return isSoundConfiguration(await getConfigurationSchema(id))
        ? { choice: parseSoundChoice(await getConfiguration(id)) }
        : null
    } catch (error) {
      // An ADE worker from before the entries. No answer at all is thrown on.
      if (/not[_ ]found/i.test(`${errorCode(error)} ${errorMessage(error)}`)) {
        return null
      }
      throw error
    }
  },
  write: (id, value) => setConfiguration({ id, value }),
}

export function useSounds() {
  return useSyncExternalStore(subscribeSounds, getSounds, getSounds)
}

/** Follows the engine's sound entries for the whole page. */
export function ConsoleSounds() {
  useEffect(() => {
    let cancelled = false
    let dispose: (() => void) | undefined
    const refresh = () => void readSounds(soundEntries)
    refresh()
    window.addEventListener('focus', refresh)
    void subscribeObserved(
      'configuration::on-updated',
      {
        filters: {
          'input.id': { $in: SOUND_SETTINGS.map(({ id }) => id) },
          'input.event_type': {
            $in: ['configuration:registered', 'configuration:updated'],
          },
        },
      },
      refresh,
    ).then(
      (off) => {
        if (cancelled) return off()
        dispose = off
        refresh()
      },
      // Without an observer the entries are still read on focus.
      () => undefined,
    )
    return () => {
      cancelled = true
      window.removeEventListener('focus', refresh)
      dispose?.()
    }
  }, [])
  return null
}
