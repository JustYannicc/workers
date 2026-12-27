import type { ReactNode } from 'react'

/**
 * The end of the message box's row: the microphone while there is nothing to
 * send, Send once there is. While the agent works both stay, because Stop isn't
 * Send and a message can still be spoken.
 *
 * Only the buttons give way to each other (`.composer-end` in
 * conversation-design.css), and nothing is unmounted: the microphone's part
 * holds the recording, and letting go of its button ends one.
 */
export function MicOrSend({
  sends,
  stops,
  actions,
  children,
}: {
  /** There is something to send, or Send has something to say. */
  sends: boolean
  /** Stop stands in Send's place. */
  stops: boolean
  /** What workers put here, the microphone among them. */
  actions: ReactNode
  children: ReactNode
}) {
  return (
    <span
      className="composer-end flex shrink-0 items-center gap-1"
      data-sends={sends || undefined}
      data-stops={stops || undefined}
    >
      {actions}
      <span className="composer-send contents">{children}</span>
    </span>
  )
}
