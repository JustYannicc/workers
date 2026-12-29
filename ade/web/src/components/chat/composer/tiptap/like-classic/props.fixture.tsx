import type { ComponentProps } from 'react'
import type { Composer } from '../../../Composer'
import type { ComposerHost } from '../../host'
import { RichComposer } from '../RichComposer'

type Props = ComponentProps<typeof Composer> &
  Pick<ComposerHost, 'sent'> &
  /** What only the rich composer has. */
  Pick<ComposerHost['files'], 'searchPullRequests'>
const nothing = () => {}

/** The rich composer under the classic one's props, so its tests run on both. */
export function RichComposerFromProps({
  options,
  folderButton,
  folderInPane,
  ...props
}: Props & {
  judge?: string
  options?: Partial<ComposerHost['options']>
  folderButton?: boolean
  folderInPane?: boolean
}) {
  const host: ComposerHost = {
    chat: {
      sessionId: props.sessionId ?? 'chat',
      composerId: props.composerId ?? 'composer',
      externalInput: props.externalInput ?? true,
      harness: props.harness,
      capabilities: props.harnessControls,
      judge: props.judge,
      keepsKeysOut: props.keepsKeysOut,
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
      runOn: props.runOn,
    },
    draft: {
      initialText: props.initialText,
      initialAttachments: props.initialAttachments,
      syncedAttachments: props.syncedAttachments,
      stored: props.storedDraft,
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
      openQuery: props.modelPickerOpenQuery,
      modelOptions: props.modelOptionChoices,
      onModelOptionsChange: props.onModelOptionsChange,
      optionsError: props.modelOptionsError,
      promptWords: props.promptWords,
      harnesses: props.harnessChoice,
      lockedReason: props.modelLockedReason,
      switching: props.modelSwitching,
    },
    commands: {
      functions: props.functionEntries,
      slash: props.slashCommands,
      skills: props.chatSkills,
      mentionContext: props.mentionContext,
      chatTitle: props.chatTitle,
    },
    files: {
      search: props.searchFiles,
      searchPullRequests: props.searchPullRequests,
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
        button: folderButton ?? !folderInPane,
        request: props.folderRequest,
      },
    },
    send: {
      submit: props.onSubmit,
      submitInBackground: props.onSubmitInBackground,
      newChat: props.newChat,
      followUp: props.followUp,
      stop: props.onStop ?? nothing,
      resume: props.onResume,
      resuming: props.resuming,
      streaming: props.isStreaming ?? false,
      stopping: props.stopping ?? false,
      queueWhileStreaming: props.queueWhileStreaming ?? false,
      submitBlocked: props.submitBlocked ?? false,
      holdSubmit: props.holdSubmit ?? false,
      whilePreparing: props.whilePreparing,
      dropHeld: props.dropHeld,
      dropHeldSubmit: props.dropHeldSubmit,
      onHeldDropped: props.onHeldDropped,
      heldSends: props.heldSends ?? OWN_HELD_SENDS,
      claimDraftSend: props.claimDraftSend ?? (() => undefined),
      compactBeforeSend: props.compactBeforeSend,
      onSentByHand: props.onSentByHand,
      answerActions: props.answerActions,
    },
    queue: props.onEditQueued
      ? {
          messages: props.queuedForEdit ?? [],
          onEdit: props.onEditQueued,
          onReserve: props.onReserveQueued ?? (async () => true),
          onRelease: props.onReleaseQueued ?? nothing,
          onAbandon: props.onAbandonQueued ?? nothing,
          onChange: props.onQueuedEditChange,
        }
      : undefined,
    sent: props.sent,
    onBrowseQueued: props.onBrowseChange ?? nothing,
    editQueuedRequest: props.editQueuedRequest,
    cancelEditRequest: props.cancelEditRequest,
    options: {
      menu: { shown: props.externalInput ?? true },
      permissions: {
        shown: props.showPermissionMode ?? true,
        mode: props.permissionMode,
        loading: props.permissionModeLoading ?? false,
        locked: props.permissionModeLocked,
        onChange: props.onPermissionModeChange,
        note: props.permissionNote,
      },
      memory: {
        shown: props.showMemoryBank ?? false,
        bank: props.memoryBank ?? null,
        onChange: props.onMemoryBankChange ?? nothing,
      },
      agent: props.agentOptions,
      agentPicker: props.agentPicker ? () => props.agentPicker : undefined,
      ...options,
    },
    workers: {
      actions: props.composerActions,
      controls: props.composerControls,
      projectControls: props.projectControls,
    },
  }
  return <RichComposer host={host} />
}

const OWN_HELD_SENDS: ComposerHost['send']['heldSends'] = { current: [] }
