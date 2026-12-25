import { useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { type AgentLook as Look, useAppearance } from '@/lib/appearance-prefs'
import { canKeep, keepAgentLook, undoAgentLook } from '@/lib/theme/chosen'
import { findTheme, type NotKept } from '@/lib/theme/library'
import { WHY } from '@/lib/theme/why'

const nameOf = (look: Look) => (look.theme ?? findTheme(look.id))?.name ?? 'iii'

/** What an agent changed, and the two answers to it. Nothing while no agent's
 *  look lies over the person's own. */
export function AgentLook() {
  const [{ agentLook, agentChange }] = useAppearance()
  if (!agentLook) return null
  // A new change starts afresh: what failed was about the one before.
  return <Answers key={agentChange} look={agentLook} />
}

function Answers({ look }: { look: Look }) {
  const [failed, setFailed] = useState<NotKept | null>(null)
  const [keeping, setKeeping] = useState(false)
  const keep = async () => {
    setKeeping(true)
    setFailed(await keepAgentLook())
    setKeeping(false)
  }
  return (
    <div className="flex min-w-0 flex-1 flex-wrap items-center gap-x-3 gap-y-1">
      <p className="min-w-0 flex-1 basis-40 [overflow-wrap:anywhere]">
        Look changed by an agent:{' '}
        <bdi className="font-medium">{nameOf(look)}</bdi>
      </p>
      <div className="flex gap-2">
        <Button type="button" variant="secondary" onClick={undoAgentLook}>
          Undo
        </Button>
        {canKeep(look) ? (
          <Button
            type="button"
            variant="ghost"
            disabled={keeping}
            onClick={() => void keep()}
          >
            Keep
          </Button>
        ) : null}
      </div>
      {failed ? (
        <p role="alert" className="basis-full text-alert">
          It wasn’t kept. {WHY[failed]}
        </p>
      ) : null}
    </div>
  )
}

/**
 * The same as a floating note. It moves nothing, so an open approval stays
 * where it is, and it is there again after a reload until one of the two is
 * pressed. As that can take a while it lies over no buttons: at the foot of the
 * sidebar, and on a phone below the chat's header.
 */
export function AgentLookNotice() {
  const [{ agentLook }] = useAppearance()
  return (
    <>
      {/* Always there: a screen reader only hears a place it knows. */}
      <span role="status" className="sr-only">
        {agentLook ? `Look changed by an agent: ${nameOf(agentLook)}` : null}
      </span>
      {agentLook ? (
        <section
          aria-label="Look changed by an agent"
          className="fixed inset-x-4 top-30 z-40 flex rounded-lg sm:top-auto sm:right-auto sm:bottom-4 sm:left-4 sm:w-49 bg-popover px-4 py-2 font-sans text-sm text-popover-foreground shadow-md ring-1 ring-popover-edge"
        >
          <AgentLook />
        </section>
      ) : null}
    </>
  )
}
