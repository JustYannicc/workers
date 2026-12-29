import type { ComponentProps } from 'react'
import type { Composer } from '../Composer'
import type { ComposerHost } from './host'

type LexicalComposerProps = ComponentProps<typeof Composer>

/**
 * Props the chat has never passed: they are for stories, tests and embedded
 * uses. Named here so that every other prop has to be mapped below.
 */
type NotFromTheChat = 'initialContent'

/** Every prop as a required key, so one that is forgotten fails to compile. */
type MappedProps = {
  [K in keyof Required<
    Omit<LexicalComposerProps, NotFromTheChat>
  >]: LexicalComposerProps[K]
}

/** The connection layer as the Lexical composer's own props. */
export function lexicalComposerProps(host: ComposerHost): MappedProps {
  const { chat, draft, models, commands, files, send, queue } = host
  const { permissions, memory } = host.options
  return {
    sessionId: chat.sessionId,
    attachmentSessionId: chat.sessionId,
    composerId: chat.composerId,
    externalInput: chat.externalInput,
    harness: chat.harness,
    harnessControls: chat.capabilities,
    blocked: chat.blocked,
    blockedPlaceholder: chat.blockedPlaceholder,
    idlePlaceholder: chat.idlePlaceholder,
    suggestion: chat.suggestion,
    inputLabel: chat.inputLabel,
    autoFocus: chat.autoFocus,
    compact: chat.compact,
    keepsKeysOut: chat.keepsKeysOut,
    showSuggestions: chat.showSuggestions,
    renderSuggestions: chat.renderSuggestions,
    header: chat.header,
    runOn: chat.runOn,

    initialText: draft.initialText,
    onTextChange: draft.onTextChange,
    initialAttachments: draft.initialAttachments,
    onAttachmentsChange: draft.onAttachmentsChange,
    syncedAttachments: draft.syncedAttachments,
    storedDraft: draft.stored,

    model: models.selected,
    modelOptions: models.options,
    catalogLoading: models.loading,
    modelProviders: models.providers,
    modelPickerOpenRequest: models.openRequest,
    modelPickerOpenQuery: models.openQuery,
    modelLocked: models.locked,
    lockedModel: models.fixed,
    onModelChange: models.onSelect,
    thinkingLevel: models.thinkingLevel,
    onThinkingLevelChange: models.onThinkingLevelChange,
    speed: models.speed,
    onSpeedChange: models.onSpeedChange,
    modelOptionChoices: models.modelOptions,
    onModelOptionsChange: models.onModelOptionsChange,
    modelOptionsError: models.optionsError,
    promptWords: models.promptWords,
    harnessChoice: models.harnesses,
    modelLockedReason: models.lockedReason,
    modelSwitching: models.switching,
    severalModels: models.several,

    functionEntries: commands.functions,
    mentionContext: commands.mentionContext,
    chatTitle: commands.chatTitle,
    slashCommands: commands.slash,
    chatSkills: commands.skills,

    searchFiles: files.search,
    onOpenFileMention: files.onOpenMention,
    showWorkingDir: files.folder.shown,
    workingDirPending: files.folder.pending,
    workingDir: files.folder.value,
    defaultWorkingDir: files.folder.fallback,
    projectColor: files.folder.color,
    workingDirNoProject: files.folder.noProject,
    worktreePicker: files.folder.worktrees,
    onWorkingDirChange: files.folder.onChange,
    workingDirLocked: false,
    workingDirError: files.folder.error,
    folderRow: files.folder.row,
    folderRequest: files.folder.request,

    onSubmit: send.submit,
    onSubmitInBackground: send.submitInBackground,
    newChat: send.newChat,
    followUp: send.followUp,
    onStop: send.stop,
    onResume: send.resume,
    resuming: send.resuming,
    isStreaming: send.streaming,
    stopping: send.stopping,
    queueWhileStreaming: send.queueWhileStreaming,
    submitBlocked: send.submitBlocked,
    holdSubmit: send.holdSubmit,
    whilePreparing: send.whilePreparing,
    dropHeld: send.dropHeld,
    dropHeldSubmit: send.dropHeldSubmit,
    onHeldDropped: send.onHeldDropped,
    heldSends: send.heldSends,
    claimDraftSend: send.claimDraftSend,
    compactBeforeSend: send.compactBeforeSend,
    onSentByHand: send.onSentByHand,
    answerActions: send.answerActions,

    queuedForEdit: queue?.messages,
    onEditQueued: queue?.onEdit,
    onReserveQueued: queue?.onReserve,
    onReleaseQueued: queue?.onRelease,
    onAbandonQueued: queue?.onAbandon,
    onQueuedEditChange: queue?.onChange,
    onBrowseChange: host.onBrowseQueued,
    editQueuedRequest: host.editQueuedRequest,
    cancelEditRequest: host.cancelEditRequest,

    permissionMode: permissions.mode,
    permissionModeLocked: permissions.locked,
    permissionModeLoading: permissions.loading,
    showPermissionMode: permissions.shown,
    onPermissionModeChange: permissions.onChange,
    permissionNote: permissions.note,
    showMemoryBank: memory.shown,
    memoryBank: memory.bank,
    onMemoryBankChange: memory.onChange,
    agentOptions: host.options.agent,
    agentPicker: host.options.agentPicker?.(),

    composerActions: host.workers.actions,
    composerControls: host.workers.controls,
    projectControls: host.workers.projectControls,
  }
}
