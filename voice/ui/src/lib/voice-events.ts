import type { ExtensionIii } from '@iii-dev/console-ui'
import type { ChoiceEvent } from './choices'
import type { ModelProgressEvent } from './types'

/** The page, its settings and every open chat share one observer per browser client. */
function sharedEvent<T>(source: string) {
  type Listener = (event: T) => void
  const clients = new WeakMap<ExtensionIii, { listeners: Set<Listener>; stop(): void }>()
  return (iii: ExtensionIii, listener: Listener) => {
    let active = clients.get(iii)
    if (!active) {
      const listeners = new Set<Listener>()
      const id = `iii::voice-ui::${source.split('::')[1]}::${Math.random().toString(36).slice(2)}`
      const off = iii.on<T>(id, (event) => {
        for (const receive of listeners) receive(event)
      })
      try {
        const end = iii.observe(source, `${id}::${iii.browserId}`)
        active = { listeners, stop() { end(); off() } }
        clients.set(iii, active)
      } catch (error) {
        off()
        throw error
      }
    }
    const subscription = active
    const receive = (event: T) => listener(event)
    subscription.listeners.add(receive)
    return () => {
      if (subscription.listeners.delete(receive) && !subscription.listeners.size) {
        clients.delete(iii)
        subscription.stop()
      }
    }
  }
}

export const onChoice = sharedEvent<ChoiceEvent>('voice::on-choice')
export const onSpeechSettings = sharedEvent<{ version: number }>('voice::on-settings-changed')
export const onModelProgress = sharedEvent<ModelProgressEvent>('voice::on-model-progress')
