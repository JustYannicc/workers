import type { StreamEvent } from '@/lib/backend/types'
import type { FunctionCallMessage } from '@/types/chat'

/**
 * The row for a call the transcript of the open chat has none for: one that a
 * sub-agent made and that waits for the person, shown in its parent's chat
 * too. It is marked, because "this chat" would mean the wrong one there.
 */
export function heldCallRow(
  event: Extract<StreamEvent, { kind: 'fcall-start' }>,
  openChatId: string,
  id: string,
): FunctionCallMessage {
  return {
    id,
    role: 'function-call',
    functionId: event.functionId,
    input: event.input,
    running: !event.pendingApproval,
    pendingApproval: event.pendingApproval,
    functionCallId: event.functionCallId,
    sessionId: event.sessionId,
    namespace: event.namespace,
    ...(event.calledNamespace
      ? { calledNamespace: event.calledNamespace }
      : {}),
    ...(event.sessionId && event.sessionId !== openChatId
      ? { fromOtherChat: true }
      : {}),
    filesystemAccess: event.filesystemAccess,
    createdAt: Date.now(),
  }
}
