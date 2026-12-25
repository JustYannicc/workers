// From T3 Code (MIT), see ade/NOTICE.
import type { Check, CheckState } from '../types'

const STATES: Record<CheckState, string> = {
  passed: 'Passed',
  failed: 'Failed',
  running: 'Running',
  waiting: 'Waits for a person',
  skipped: 'Skipped',
}

/** The service's own word, and that nothing depends on it. */
export function checkWords(check: Check): string {
  const word = check.name_of_state
    ? check.name_of_state.replaceAll('_', ' ')
    : STATES[check.state]
  const name = word.charAt(0).toUpperCase() + word.slice(1)
  return check.optional ? `${name}, may fail` : name
}

/** A failed job that is allowed to fail needs nobody. */
const needsSomebody = (check: Check) =>
  check.state === 'waiting' || (check.state === 'failed' && !check.optional)

export function groupChecks(checks: readonly Check[]) {
  return {
    attention: checks.filter(needsSomebody),
    running: checks.filter(({ state }) => state === 'running'),
    done: checks.filter(
      (check) => check.state !== 'running' && !needsSomebody(check),
    ),
  }
}

export type ChecksTone = 'failed' | 'waiting' | 'running' | 'passed'

/** All of them in a few words, and how they stand. */
export function summarizeChecks(checks: readonly Check[]): {
  tone: ChecksTone
  text: string
} {
  const { attention, running } = groupChecks(checks)
  const failed = attention.filter(({ state }) => state === 'failed').length
  const waiting = attention.length - failed
  const parts = [
    failed && `${failed} failed`,
    waiting && `${waiting} waiting`,
    running.length && `${running.length} running`,
  ].filter(Boolean)
  return {
    tone: failed
      ? 'failed'
      : waiting
        ? 'waiting'
        : running.length
          ? 'running'
          : 'passed',
    text: parts.length
      ? `${parts.join(' · ')} of ${checks.length}`
      : 'All checks passed',
  }
}
