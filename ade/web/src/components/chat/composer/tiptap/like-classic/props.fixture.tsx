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
  ...props
}: Props & { options?: Partial<ComposerHost['options']> }) {
  const host: ComposerHost = {
    chat: {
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
      agentExample: props.agentExample,
      renderSuggestions: props.renderSuggestions,
      header: props.header,
    },
    draft: {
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
      openQuery: props.modelPickerOpenQuery,
      modelOptions: props.modelOptionChoices,
      onModelOptionsChange: props.onModelOptionsChange,
      optionsError: props.modelOptionsError,
      harnesses: props.harnessChoice,
      lockedReason: props.modelLockedReason,
      switching: props.modelSwitching,
    },
    commands: {
      functions: props.functionEntries,
      mentionContext: props.mentionContext,
      slash: props.slashCommands,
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
        error: props.workingDirError,
        row: props.folderRow ?? true,
        request: props.folderRequest,
        openInHeadline: props.openInHeadline,
        ownWorktree: props.ownWorktree,
        onChange: props.onWorkingDirChange ?? nothing,
      },
    },
    send: {
      submit: props.onSubmit,
      stop: props.onStop ?? nothing,
      streaming: props.isStreaming ?? false,
      stopping: props.stopping ?? false,
      queueWhileStreaming: props.queueWhileStreaming ?? false,
      submitBlocked: props.submitBlocked ?? false,
      holdSubmit: props.holdSubmit ?? false,
      dropHeld: props.dropHeld ?? 0,
      onHeldDropped: (why) => props.onHeldDropped?.(why),
      heldSends: props.heldSends ?? OWN_HELD_SENDS,
      claimDraftSend: props.claimDraftSend ?? (() => undefined),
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
        }
      : undefined,
    sent: props.sent,
    onBrowseQueued: props.onBrowseChange ?? nothing,
    editQueuedRequest: props.editQueuedRequest,
    options: {
      menu: { shown: props.externalInput ?? true },
      permissions: {
        shown: props.showPermissionMode ?? true,
        mode: props.permissionMode,
        loading: props.permissionModeLoading ?? false,
        lockedReason: props.permissionModeLocked,
        readAgain: props.onReadPermissionMode,
        note: props.permissionNote,
        onChange: props.onPermissionModeChange,
      },
      memory: {
        shown: props.showMemoryBank ?? false,
        bank: props.memoryBank ?? null,
        onChange: props.onMemoryBankChange ?? nothing,
      },
      agent: props.agentOptions,
      agentPicker: props.agentPicker,
      ...options,
    },
    workers: {
      actions: props.composerActions,
      dictate: props.onDictate,
      controls: props.composerControls,
      projectControls: props.projectControls,
    },
  }
  return <RichComposer host={host} />
}

const OWN_HELD_SENDS = { current: [] as string[] }
