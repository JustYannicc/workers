import { type ComponentProps, useRef } from 'react'
import type { Composer } from '../../../Composer'
import type { HeldSend } from '../../held-sends'
import type { ComposerHost } from '../../host'
import { RichComposer } from '../RichComposer'

type Props = ComponentProps<typeof Composer>
const nothing = () => {}

/** The rich composer under the classic one's props, so its tests run on both. */
export function RichComposerFromProps(props: Props) {
  const heldSends = useRef<HeldSend[]>([])
  const host: ComposerHost = {
    chat: {
      keepsKeysOut: props.keepsKeysOut,
      sessionId: props.sessionId ?? 'chat',
      composerId: props.composerId ?? 'composer',
      externalInput: props.externalInput ?? true,
      harness: props.harness,
      capabilities: props.harnessControls,
      blocked: props.blocked ?? false,
      blockedPlaceholder: props.blockedPlaceholder,
      idlePlaceholder: props.idlePlaceholder,
      suggestion: props.suggestion,
      inputLabel: props.inputLabel,
      autoFocus: props.autoFocus ?? false,
      compact: props.compact,
      showSuggestions: props.showSuggestions ?? false,
      renderSuggestions: props.renderSuggestions,
      header: props.header,
    },
    draft: {
      storedDraft: props.storedDraft,
      initialText: props.initialText,
      initialAttachments: props.initialAttachments,
      syncedAttachments: props.syncedAttachments,
      onTextChange: props.onTextChange ?? nothing,
      onAttachmentsChange: props.onAttachmentsChange ?? nothing,
    },
    models: {
      selected: props.model,
      options: props.modelOptions,
      loading: props.catalogLoading,
      providers: props.modelProviders,
      openRequest: props.modelPickerOpenRequest,
      locked: props.modelLocked ?? false,
      fixed: props.lockedModel,
      onSelect: props.onModelChange,
      thinkingLevel: props.thinkingLevel,
      onThinkingLevelChange: props.onThinkingLevelChange,
      speed: props.speed,
      onSpeedChange: props.onSpeedChange,
      harnesses: props.harnessChoice,
      openQuery: props.modelPickerOpenQuery,
      picksForQueued: props.picksForQueued,
      modelOptions: props.modelOptionChoices,
      onModelOptionsChange: props.onModelOptionsChange,
      optionsError: props.modelOptionsError,
      lockedReason: props.modelLockedReason,
      switching: props.modelSwitching,
    },
    commands: {
      slashCommands: props.slashCommands,
      functions: props.functionEntries,
      mentionContext: props.mentionContext,
      chatTitle: props.chatTitle,
    },
    files: {
      search: props.searchFiles,
      onOpenMention: props.onOpenFileMention,
      folder: {
        shown: props.showWorkingDir ?? false,
        pending: props.workingDirPending ?? false,
        value: props.workingDir ?? null,
        fallback: props.defaultWorkingDir,
        color: props.projectColor,
        noProject: props.workingDirNoProject,
        worktrees: props.worktreePicker,
        onChange: props.onWorkingDirChange ?? nothing,
        error: props.workingDirError,
        row: props.folderRow,
        worktree: props.worktreeChoice,
        request: props.folderRequest,
        inRow: props.folderInRow,
        openInHeadline: props.openInHeadline,
      },
    },
    send: {
      onResume: props.onResume,
      resuming: props.resuming,
      followUp: props.followUp,
      dropHeldSubmit: props.dropHeldSubmit,
      submit: props.onSubmit,
      submitInBackground: props.onSubmitInBackground,
      newChat: props.newChat,
      stop: props.onStop ?? nothing,
      streaming: props.isStreaming ?? false,
      stopping: props.stopping ?? false,
      queueWhileStreaming: props.queueWhileStreaming ?? false,
      submitBlocked: props.submitBlocked ?? false,
      holdSubmit: props.holdSubmit ?? false,
      insertsWait: props.insertsWait,
      dropHeld: props.dropHeld,
      onHeldDropped: props.onHeldDropped,
      onHeld: props.onHeld,
      heldSends: props.heldSends ?? heldSends,
      claimDraftSend: props.claimDraftSend ?? (() => undefined),
      onSentByHand: props.onSentByHand,
    },
    queue: props.queuedForEdit || props.onEditQueued
      ? {
          messages: props.queuedForEdit ?? [],
          onEdit: props.onEditQueued ?? nothing,
          onReserve: props.onReserveQueued ?? (async () => true),
          onRelease: props.onReleaseQueued ?? nothing,
          onAbandon: props.onAbandonQueued ?? nothing,
        }
      : undefined,
    onBrowseQueued: props.onBrowseChange ?? nothing,
    editQueuedRequest: props.editQueuedRequest,
    onQueuedEditChange: props.onQueuedEditChange,
    cancelEditRequest: props.cancelEditRequest,
    options: {
      permissions: {
        permissionModeLocked: props.permissionModeLocked,
        shown: props.showPermissionMode ?? true,
        mode: props.permissionMode,
        loading: props.permissionModeLoading ?? false,
        onChange: props.onPermissionModeChange,
        note: props.permissionNote,
      },
      memory: {
        shown: props.showMemoryBank ?? false,
        bank: props.memoryBank ?? null,
        onChange: props.onMemoryBankChange ?? nothing,
      },
      agent: props.agentOptions,
      agentPicker: props.agentPicker,
    },
    workers: {
      actions: props.composerActions,
      controls: props.composerControls,
      projectControls: props.projectControls,
    },
  }
  return <RichComposer host={host} />
}
