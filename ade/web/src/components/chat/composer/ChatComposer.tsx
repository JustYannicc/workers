import type { ComposerChoice } from '@/lib/composer-choice'
import { Composer } from '../Composer'
import type { ComposerHost } from './host'
import { lexicalComposerProps } from './lexical-props'
import { RichComposer } from './tiptap/RichComposer'

/**
 * The composer under a conversation. The chat talks to it through `host`
 * alone, so which composer is behind it is decided here and nowhere else.
 * `choice` comes from the chat, not from a hook here: a switch has to build
 * the host again, or the next composer would open with an old draft.
 */
export function ChatComposer({
  host,
  choice,
}: {
  host: ComposerHost
  choice: ComposerChoice
}) {
  return choice === 'rich' ? (
    <RichComposer host={host} />
  ) : (
    <Composer {...lexicalComposerProps(host)} />
  )
}
