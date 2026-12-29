/**
 * The line over the page that says who has control of the tab, with the button
 * that takes it or gives it back. Always there on a worker that knows control,
 * so that taking a tab never moves the page under the pointer.
 */

import { Button } from '@iii-dev/console-ui'
import { cn } from '../lib/cn'
import type { Controller } from './useTabControl'

const LABELS: Record<Exclude<Controller, 'none'>, string> = {
  you: 'You have control',
  somebody: 'Somebody else has control',
  agent: 'The agent is working here',
  nobody: 'Watching',
}

export function controlLabel(
  controller: Exclude<Controller, 'none'>,
  busy: boolean,
  agentWorking: boolean,
  away: boolean,
): string {
  if (busy) return controller === 'agent' ? "Waiting for the agent's step to end" : 'One moment'
  if (controller === 'you' && agentWorking) {
    return "You have control. The agent's last step is still running"
  }
  if (away && controller !== 'you' && controller !== 'somebody') {
    return 'You gave the tab back by being away'
  }
  return LABELS[controller]
}

export function ControlBar({
  controller,
  busy,
  agentWorking,
  away,
  asked,
  onTake,
  onGiveBack,
}: {
  controller: Controller
  busy: boolean
  /** An agent's step is under way, whoever has the tab. */
  agentWorking: boolean
  /** The person had the tab, and it ended while they were gone. */
  away: boolean
  /** A click was turned away because an agent is in the middle of a step. */
  asked: boolean
  onTake: () => void
  onGiveBack: () => void
}) {
  if (controller === 'none') return null
  const yours = controller === 'you'
  return (
    <div className={cn('br-ui-control', yours && 'is-yours')}>
      <span role="status">
        {asked && controller === 'agent' && !busy
          ? 'The agent is in the middle of a step. Take control to click and type'
          : controlLabel(controller, busy, agentWorking, away)}
      </span>
      {controller === 'somebody' ? null : (
        <Button
          variant={asked && !yours ? 'primary' : 'ghost'}
          size="sm"
          disabled={busy}
          onClick={yours ? onGiveBack : onTake}
        >
          {yours ? 'Give it back' : 'Take control'}
        </Button>
      )}
    </div>
  )
}
