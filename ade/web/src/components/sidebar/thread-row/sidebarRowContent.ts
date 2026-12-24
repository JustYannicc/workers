import type { SidebarRowItemId } from '@/lib/sidebar-row-layout'
import type { SidebarRowContent } from './sidebarRowLines'
import { resolveThreadProviderStack } from './threadStatus'
import type { SidebarThreadRowProps } from './types'

/**
 * The layout's items a row has something for: a line that holds nothing else
 * folds away. T3 Code asks what each item drew; the windowed list has to know
 * before the row is drawn.
 */
export function sidebarRowContent(
  row: Pick<
    SidebarThreadRowProps,
    | 'thread'
    | 'project'
    | 'providerEntryByInstanceId'
    | 'environmentLabel'
    | 'terminals'
    | 'pullRequestBadge'
    | 'issueBadge'
  >,
): SidebarRowContent {
  const { thread } = row
  const provider = resolveThreadProviderStack(thread).at(-1) ?? ''
  const has: Partial<Record<SidebarRowItemId, unknown>> = {
    title: true,
    time: true,
    spacer: true,
    projectIcon: row.project,
    projectName: row.project,
    environment: row.environmentLabel,
    branch: thread.branch,
    terminals: row.terminals,
    subagents: thread.runningSubagentCount > 0,
    pullRequest: row.pullRequestBadge,
    issues: row.issueBadge,
    agents: row.providerEntryByInstanceId.has(provider),
  }
  return new Set(
    (Object.keys(has) as SidebarRowItemId[]).filter((id) => has[id]),
  )
}
