import { uid } from '@/hooks/use-conversations'
import { workingDirScopeNotice } from '@/lib/working-dir'
import type { SystemMessage, WorkingDirScope } from '@/types/chat'

export function makeSystemNotice(
  content: string,
  tone: 'info' | 'warn' | 'error' = 'info',
): SystemMessage {
  return { id: uid(), role: 'system', content, tone, createdAt: Date.now() }
}

/** The scope-change row: the plain sentence plus the structured before/after. */
export function makeWorkingDirNotice(scope: WorkingDirScope): SystemMessage {
  const notice = workingDirScopeNotice(scope)
  return {
    ...makeSystemNotice(notice.content),
    kind: 'working-dir',
    scope: notice.scope,
  }
}
