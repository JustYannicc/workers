import { EngineGlyph, useEngineChoices } from '@/components/engine/EngineList'
import { engineUi } from '@/components/engine/engine-ui'
import { ComposerPill } from '@/components/ui/ComposerPill'
import { bootEngineId } from '@/lib/engine-storage'

/**
 * Which machine a new chat runs on, at the head of the row under its box. As
 * in T3 Code it is only there when there is more than one to be on.
 */
export function NewChatMachine() {
  const choices = useEngineChoices()
  const here = choices.find((choice) => choice.id === bootEngineId())
  if (!here || choices.length < 2) return null
  // As the header calls the one this page started on.
  const name = here.home && here.kind === 'local' ? 'Local engine' : here.name
  return (
    <ComposerPill
      data-new-chat-machine=""
      onClick={engineUi.openList}
      aria-label={`Machine: ${name}. Switch machine`}
    >
      <EngineGlyph kind={here.kind} />
      <span className="truncate">{name}</span>
    </ComposerPill>
  )
}
