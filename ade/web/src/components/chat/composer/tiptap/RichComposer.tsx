import { Plus, TriangleAlert, X } from '@iii-workers/icons'
import {
  type PointerEvent,
  type ReactNode,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import { PermissionButton } from '@/components/permissions/PermissionButton'
import { PermissionModePicker } from '@/components/permissions/PermissionModePicker'
import { PermissionNotePill } from '@/components/permissions/PermissionNotePill'
import { Button } from '@/components/shadcn/button'
import { IconButton } from '@/components/ui/IconButton'
import { UNMOUNT_WHEN_LEFT } from '@/components/workspace/kept-workspaces'
import { MOBILE_LAYOUT_QUERY, useMediaQuery } from '@/hooks/use-media-query'
import {
  formatMegabytes,
  MAX_ATTACHMENT_BYTES,
} from '@/lib/attachments/from-files'
import { requestsRule } from '@/lib/backend/acp-options'
import type { SkillEntry } from '@/lib/backend/directory-prompts'
import { markComposerUsed } from '@/lib/composer-insert'
import { ComposerSendingContext } from '@/lib/composer-send'
import { ALL_HARNESS_CAPABILITIES } from '@/lib/harnesses'
import { formatMention } from '@/lib/mentions/token'
import { keptReference } from '@/lib/pasted-keys/store'
import { useSendKey } from '@/lib/send-key'
import { readCommandsOf, useGoesToAgent } from '@/lib/slash-lists'
import { skillName } from '@/lib/tool-switches'
import { cn } from '@/lib/utils'
import { AttachmentButton } from '../../AttachmentButton'
import { GENERIC_COMPOSER_PLACEHOLDER } from '../../agent-defaults'
import { AgentOptionsMenu } from '../../agent-options/AgentOptionsMenu'
import { BankPicker } from '../../BankPicker'
import {
  ChatSettingsSheet,
  type ChatSettingsStart,
} from '../../ChatSettingsSheet'
import { CompactBeforeSendChip } from '../../CompactBeforeSendChip'
import { ComposerModelPicker } from '../../ComposerModelPicker'
import { composerCardClass } from '../../composer-chrome'
import { stageComposerHandoff } from '../../composer-handoff'
import { animateComposerHeight } from '../../composer-height'
import { DirectoryPicker } from '../../DirectoryPicker'
import { focusProjectControl } from '../../folder-request'
import { usePastedKeysInDraft } from '../../pasted-keys/use-pasted-keys'
import { useSecretCommand } from '../../pasted-keys/use-secret-command'
import { StarterPrompts } from '../../StarterPrompts'
import { mentionDroppedChat, useFileDrop } from '../../use-file-drop'
import { useModelChords } from '../../use-model-chords'
import type { ComposerHost, SendWay } from '../host'
import {
  suggestionPlaceholder,
  UseSuggestion,
} from '../next-prompt/NextPromptHint'
import { useNextPromptKeys } from '../next-prompt/use-next-prompt-keys'
import { useSuggestionRoom } from '../next-prompt/use-suggestion-room'
import { useSendLock } from '../send-lock/use-send-lock'
import { StashBadge, StashList, StashStatus } from '../stash/StashList'
import { useComposerStash } from '../stash/use-composer-stash'
import { useFinishFirst } from '../use-finish-first'
import { ComposerMenu, type ComposerMenuHandle } from './ComposerMenu'
import { DraftEditor, type DraftEditorHandle } from './DraftEditor'
import { usePromptWords } from './prompt-words'
import { SendButton } from './SendButton'
import { SkillPhraseCard } from './SkillPhraseCard'
import { appendReference, insertReference } from './secret-reference'
import { tellAboutChat } from './skill-phrases'
import { useDraftState } from './use-draft-state'
import { useEditorView } from './use-editor-state'
import { useSkillByMeaning } from './use-skill-by-meaning'
import '../../conversation-design.css'
import '../prompt-words.css'

/** A control that folds to its icon in a narrow pane (`.composer-fold`). */
function Fold({ name, children }: { name: string; children: ReactNode }) {
  return (
    <span
      className="composer-fold flex shrink-0 items-center gap-1"
      data-fold={name}
    >
      {children}
    </span>
  )
}

/**
 * A finger on a button must not take the caret: that drops the keyboard and
 * moves the button away. A press in something the button opened, which React
 * hands up here too, is that thing's own.
 */
function keepCaret(event: PointerEvent<HTMLElement>): void {
  if (event.currentTarget.contains(event.target as Node)) event.preventDefault()
}

/** The TipTap composer, behind the same host as the classic one. */
export function RichComposer({ host }: { host: ComposerHost }) {
  const { chat, models, files, send, options, workers } = host
  const { answerActions } = send
  const answering = answerActions !== undefined
  const capabilities = chat.capabilities ?? ALL_HARNESS_CAPABILITIES
  const phone = useMediaQuery(MOBILE_LAYOUT_QUERY)
  const sendKey = useSendKey()
  const shellRef = useRef<HTMLDivElement>(null)
  const cardRef = useRef<HTMLDivElement>(null)
  const slotRef = useRef<HTMLDivElement>(null)
  const editorRef = useRef<DraftEditorHandle>(null)
  const menuRef = useRef<ComposerMenuHandle>(null)
  const fileInputRef = useRef<HTMLInputElement>(null)
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [settingsPage, setSettingsPage] =
    useState<ChatSettingsStart>('settings')
  const openSettings = useCallback((page: ChatSettingsStart) => {
    setSettingsPage(page)
    setSettingsOpen(true)
  }, [])

  // A phone's one row, and the narrowest panes, keep the model picker in the
  // settings sheet only: a request to open it opens that.
  const oneRow = phone && chat.compact === true
  const { openRequest } = models
  const answered = useRef(openRequest)
  useEffect(() => {
    if (answered.current === openRequest) return
    answered.current = openRequest
    const picker = shellRef.current?.querySelector('.composer-mobile-model')
    const hidden = picker && getComputedStyle(picker).display === 'none'
    if (oneRow || (phone && hidden)) {
      setSettingsPage('settings')
      setSettingsOpen(true)
    }
  }, [openRequest, phone, oneRow])

  const lock = useSendLock(chat.sessionId)
  const sendLocked = lock?.on === true
  // A pasted key becomes a chip above the draft, and a secret only its name.
  const pastedKeys = usePastedKeysInDraft({
    shell: shellRef,
    sessionId: chat.sessionId,
    enabled: chat.keepsKeysOut === undefined ? false : chat.keepsKeysOut,
    draft: () => editorRef.current?.read().text ?? '',
    append: (text) => appendReference(editorRef.current, text),
    insert: (text) => insertReference(editorRef.current, text),
  })
  const state = useDraftState(
    host,
    editorRef,
    shellRef,
    sendLocked,
    pastedKeys.holdsSend,
  )
  // The menu and the height follow the editor on the page.
  const [editor, setEditor] =
    useState<ReturnType<DraftEditorHandle['editor']>>(null)
  const view = useEditorView(editor)
  useLayoutEffect(() => {
    if (view && !view.isDestroyed && slotRef.current) {
      return animateComposerHeight(slotRef.current, view.dom)
    }
  }, [view])
  useSkillByMeaning(editor, chat.judge)
  const { harness } = chat
  useEffect(() => {
    if (!editor) return
    const read = () => readCommandsOf(harness)
    // The chat can move to another harness under the caret.
    if (editor.isFocused) read()
    editor.on('focus', read)
    return () => {
      editor.off('focus', read)
    }
  }, [editor, harness])
  const chatSkills = host.commands.skills
  const goesToAgent = useGoesToAgent({
    harness,
    compact: capabilities.compact,
    page: host.commands.slash,
  })
  useLayoutEffect(() => {
    if (view && !view.isDestroyed) {
      const isOff = (skill: SkillEntry) =>
        Boolean(chatSkills?.off(skillName(skill)))
      tellAboutChat(view, { goesToAgent, isOff })
    }
  }, [view, goesToAgent, chatSkills])
  const prompt = usePromptWords(editor, models.promptWords)

  // Whether the person wrote in this box, or the page alone put words there.
  const typedRef = useRef(false)
  useEffect(() => {
    const box = shellRef.current
    if (!box) return
    const typed = (event: Event) => {
      const kind = event instanceof InputEvent ? event.inputType : 'paste'
      if (/^(paste|insert(?!Paragraph|LineBreak))/.test(kind))
        typedRef.current = true
    }
    box.addEventListener('beforeinput', typed, true)
    box.addEventListener('paste', typed, true)
    return () => {
      box.removeEventListener('beforeinput', typed, true)
      box.removeEventListener('paste', typed, true)
    }
  }, [])

  const slash = useSecretCommand(host.commands.slash, pastedKeys.addSecret)
  const secrets = pastedKeys.addSecret && {
    names: pastedKeys.names,
    refer: (name: string) =>
      pastedKeys.names.includes(name)
        ? pastedKeys.referTo(name)
        : insertReference(editorRef.current, keptReference(name)),
    add: pastedKeys.addSecret,
  }

  /** Enter and the button: the person's own hand. */
  const submit = (way?: SendWay) =>
    state.submit(
      ({ text, attachments }) => {
        if (answering) return
        if (text) {
          send.onSentByHand?.({
            text,
            typed: typedRef.current,
            withFiles: attachments.length > 0,
          })
          typedRef.current = false
        }
        // The sent bubble forms out of where the words were.
        const rect = shellRef.current
          ?.querySelector('.composer-editor > :first-child')
          ?.getBoundingClientRect()
        stageComposerHandoff(rect && rect.width > 0 ? rect : null)
      },
      undefined,
      way,
    )
  // A dictation in this composer: its words belong to the message that is sent.
  const { sending, send: sendDraft } = useFinishFirst(submit, chat.sessionId)
  const background = send.submitInBackground
    ? { newChat: send.newChat === true, submit: sendDraft }
    : undefined

  // The running turn keeps the options it started with.
  const locked = send.streaming || chat.blocked
  // With harnesses to look at, the picker opens during a turn too, and says why
  // nothing in it can be changed.
  const modelPaused =
    send.streaming && !chat.blocked && models.harnesses
      ? 'Wait for the current turn to finish.'
      : null
  useModelChords(shellRef, models, {
    enabled: !(
      locked ||
      models.locked ||
      models.switching ||
      models.fixed ||
      models.lockedReason
    ),
    effort: capabilities.model && capabilities.effort && prompt.at === 'none',
  })
  const permissionModeDecides =
    options.permissions.shown &&
    (!options.agent ||
      options.agent.view.modeFollows ||
      requestsRule(options.agent.view) === null)
  const dragging = useFileDrop({
    anchorRef: shellRef,
    disabled: state.blocked,
    onFiles: (picked, folders) => void state.attachFiles(picked, folders),
    ...mentionDroppedChat({
      sessionId: chat.sessionId,
      chatTitle: host.commands.chatTitle,
      mention: (provider, id) =>
        editorRef.current?.mention(formatMention(provider, id)),
    }),
  })

  const openFile = files.onOpenMention
  const chips = useMemo(
    () => ({ attachments: state.files, openFile }),
    [state.files, openFile],
  )
  const placeholder = chat.blocked
    ? (chat.blockedPlaceholder ?? 'chat unavailable…')
    : send.streaming && !answering
      ? send.queueWhileStreaming
        ? 'Queue a message…'
        : 'Generating a response…'
      : (chat.idlePlaceholder ?? GENERIC_COMPOSER_PLACEHOLDER)

  const stash = useComposerStash(shellRef, chat, state)
  const { suggestion } = chat
  const acceptSuggestion = (text: string) => {
    // What was typed before is gone: these words are the page's.
    typedRef.current = false
    editorRef.current?.insertText(text)
    editorRef.current?.focus()
  }
  useNextPromptKeys(shellRef, suggestion, acceptSuggestion)
  const suggestionRoom = useSuggestionRoom(suggestion, !state.hasContent)

  const { folder } = files
  const inFolder = folder.shown || folder.pending
  const tray = inFolder && folder.row !== false
  // Gone from sight it stays mounted: a worker's control that is making a
  // worktree when the first message goes still moves the chat, or says why not.
  const hadTray = useRef(false)
  if (tray) hadTray.current = true
  const trayRef = useRef<HTMLDivElement>(null)
  const { request: folderRequest } = folder
  const handledRequest = useRef(folderRequest)
  // The row's picker takes a request for the folder itself.
  useEffect(() => {
    if (!folderRequest || handledRequest.current === folderRequest) return
    handledRequest.current = folderRequest
    if (!tray) {
      openSettings(folderRequest.part === 'folder' ? 'directory' : 'branch')
    } else if (folderRequest.part === 'branch') {
      // After the palette has given the focus back.
      requestAnimationFrame(() => focusProjectControl(trayRef.current))
    }
  }, [folderRequest, tray, openSettings])

  const { menu } = options
  const handledOpen = useRef(menu.openRequest)
  useEffect(() => {
    if (handledOpen.current === menu.openRequest) return
    handledOpen.current = menu.openRequest
    openSettings('settings')
  }, [menu.openRequest, openSettings])
  // Gone while it was open, the menu doesn't come back open.
  useEffect(() => {
    if (!phone && !menu.shown) setSettingsOpen(false)
  }, [phone, menu.shown])

  const [agentName, setAgentName] = useState<string | null>(null)
  const [agentPage, setAgentPage] = useState<HTMLElement | null>(null)
  const agentPicker = options.agentPicker?.({
    page: agentPage,
    onName: setAgentName,
    onDone: () => setSettingsOpen(false),
  })

  const { permissions, memory } = options

  const draftEditor = (
    <DraftEditor
      ref={editorRef}
      chatId={chat.sessionId}
      onEditor={setEditor}
      initialText={host.draft.initialText ?? ''}
      initialChips={host.draft.initialAttachments ?? []}
      placeholder={placeholder}
      {...(suggestion && suggestionPlaceholder(suggestion, acceptSuggestion))}
      ariaLabel={chat.inputLabel ?? 'message composer'}
      disabled={state.blocked}
      autoFocus={chat.autoFocus && !state.blocked}
      chips={chips}
      keys={{
        sendKey,
        sendLocked,
        submit: () => sendDraft(),
        submitOpposite: send.followUp ? () => sendDraft('opposite') : undefined,
        background,
        menu: (event) => menuRef.current?.onKey(event) ?? false,
        history: state.history,
      }}
      onChange={(text, ids) => {
        // Emptied again: what comes next can be the page's.
        if (!text.trim()) typedRef.current = false
        state.onEditorChange(text, ids)
      }}
      onPaste={state.onPaste}
      onCopy={state.onCopy}
    />
  )
  const compactFirst = send.streaming ? undefined : send.compactBeforeSend
  const sendButton = (
    <>
      {answerActions}
      {!answering && compactFirst ? (
        <CompactBeforeSendChip {...compactFirst} narrow={phone} />
      ) : null}
      {answering && !send.streaming ? null : (
        <SendButton
          streaming={send.streaming}
          stopping={send.stopping}
          hasContent={state.hasContent}
          // What can't go into the queue either leaves the button to Stop.
          queues={
            send.queueWhileStreaming &&
            !answering &&
            (!send.submitBlocked || send.holdSubmit === true)
          }
          compacts={compactFirst ? !compactFirst.keep : false}
          disabled={state.blocked || (send.submitBlocked && !send.holdSubmit)}
          waits={state.waits}
          lock={lock}
          followUp={send.followUp}
          onSend={(opposite) => sendDraft(opposite ? 'opposite' : undefined)}
          onStop={send.stop}
          onResume={chat.blocked ? undefined : send.resume}
          resuming={send.resuming}
        />
      )}
    </>
  )
  const settingsButton = (
    <Button
      variant="secondary"
      size={oneRow ? 'icon-touch' : 'icon-lg'}
      onPointerDown={keepCaret}
      onClick={() => openSettings('settings')}
      aria-label="attach files, model and settings"
    >
      <Plus aria-hidden />
    </Button>
  )
  const { note, mode, loading } = options.permissions
  // In both phone layouts: a message can be sent from either.
  const permissionButton =
    note || permissionModeDecides ? (
      <PermissionButton
        note={note}
        mode={loading ? null : (mode ?? null)}
        // A note is explained in the sheet; a mode is picked on its page.
        onOpen={() => openSettings(note ? 'settings' : 'permissions')}
      />
    ) : null
  const modelPicker = (
    <ComposerModelPicker
      {...models}
      prompt={prompt}
      harness={chat.harness}
      capabilities={capabilities}
      disabled={locked && !modelPaused}
      pausedReason={modelPaused}
      layout={phone ? 'narrow' : 'wide'}
    />
  )

  const fillFromSuggestion = (prompt: string) => {
    if (state.hasContent) return
    // What was typed before is gone: these words are the page's.
    typedRef.current = false
    editorRef.current?.insertText(prompt)
    editorRef.current?.focus()
  }

  // Where the row above or an open Context pane has the folder, a desktop
  // doesn't list it again.
  const listsFolder =
    folder.shown && (phone || (folder.button === true && !tray))
  // The same for the menu, once it was open on the folder: it can be the last
  // entry, and go when the pane opens.
  const hadControls = useRef(false)
  if (settingsOpen && listsFolder && workers.projectControls)
    hadControls.current = true
  const mountsMenu =
    menu.shown || (hadControls.current && Boolean(workers.projectControls))
  // Behind the phone's "+", or the desktop's "Chat options".
  const settings = (
    <ChatSettingsSheet
      presentation={phone ? 'sheet' : 'menu'}
      hidden={!phone && !menu.shown}
      open={settingsOpen}
      openAt={settingsPage}
      // Its own button opens the list, wherever the palette led to before.
      onOpenChange={(open) =>
        open ? openSettings('settings') : setSettingsOpen(false)
      }
      model={models.selected}
      modelOptions={models.options}
      harness={chat.harness}
      harnessChoice={models.harnesses}
      modelLockedReason={models.lockedReason ?? modelPaused}
      modelSwitching={models.switching}
      severalModels={models.several}
      modelProviders={models.providers}
      showReasoningEffort={capabilities.effort}
      modelOptionChoices={models.modelOptions}
      onModelOptionsChange={models.onModelOptionsChange}
      modelOptionsError={models.optionsError}
      prompt={prompt}
      catalogLoading={models.loading}
      permissionMode={permissions.mode}
      permissionModeLocked={options.permissions.locked}
      permissionModeLoading={permissions.loading}
      // A desktop has a button for these beside the menu, always.
      showPermissionMode={phone && permissionModeDecides}
      permissionNote={phone ? permissions.note : null}
      thinkingLevel={models.thinkingLevel}
      speed={models.speed}
      onSpeedChange={models.onSpeedChange}
      showWorkingDir={listsFolder}
      workingDir={folder.value}
      workingDirLocked={folder.locked}
      workingDirError={folder.error}
      showMemoryBank={memory.shown}
      memoryBank={memory.bank}
      defaultWorkingDir={folder.fallback}
      worktreePicker={folder.worktrees}
      workingDirNoProject={folder.noProject}
      disabled={locked}
      offReason={
        // The agent alone is never off.
        !(phone || memory.shown || listsFolder)
          ? undefined
          : send.streaming
            ? "What's off can't be changed while the agent works."
            : chat.blocked
              ? "What's off can't be changed until the harness runs."
              : undefined
      }
      showModel={phone && (capabilities.model || Boolean(models.harnesses))}
      modelDisabled={models.locked || models.fixed !== undefined}
      onModelChange={models.onSelect}
      onMemoryBankChange={memory.onChange}
      onWorkingDirChange={folder.onChange}
      onThinkingLevelChange={models.onThinkingLevelChange}
      onPermissionModeChange={permissions.onChange}
      stash={
        !phone || state.blocked
          ? undefined
          : {
              label: state.hasContent ? 'Stash the draft' : 'Open the stash',
              onPress: () => {
                setSettingsOpen(false)
                stash.press()
              },
            }
      }
      attachDisabled={state.blocked}
      // On a desktop these stay in the toolbar: they hold state, so once.
      controls={phone ? workers.controls : undefined}
      agent={
        agentPicker && agentName !== null
          ? { name: agentName, pageRef: setAgentPage }
          : undefined
      }
      projectControls={workers.projectControls}
      agentOptions={phone ? options.agent : null}
      running={send.streaming}
      agentOptionsDisabled={chat.blocked}
      onAttachFiles={
        phone && capabilities.attachments
          ? () => {
              // Inside the tap, so the browser lets the picker open.
              fileInputRef.current?.click()
              setSettingsOpen(false)
            }
          : undefined
      }
      onStartInBackground={
        phone && background?.newChat && state.hasContent && !answering
          ? () => {
              setSettingsOpen(false)
              background.submit('new')
            }
          : undefined
      }
    />
  )

  return (
    <div
      ref={shellRef}
      {...pastedKeys.capture}
      onFocusCapture={() => markComposerUsed(chat.composerId)}
      data-composer="rich"
      // Its editor starts over when its effects do, with the draft as the chat
      // has it, so the page is not kept behind another workspace.
      {...UNMOUNT_WHEN_LEFT}
      data-composer-id={chat.composerId}
      data-composer-streaming={send.streaming || undefined}
      data-composer-compact={oneRow || undefined}
      data-composer-answering={answering || undefined}
      data-composer-welcome={chat.showSuggestions || undefined}
      // learn-iii-composer: tour anchor (workers/learn-iii). Do not remove.
      className="learn-iii-composer composer-shell relative"
    >
      {tray || stash.rows.length > 0 || (hadTray.current && inFolder) ? (
        <div
          ref={trayRef}
          className={
            tray || stash.rows.length > 0
              ? 'composer-tray flex min-w-0 items-center gap-2 text-sm text-ink-faint'
              : 'hidden'
          }
        >
          <div
            className={
              tray ? 'flex min-w-0 flex-1 items-center gap-0.5' : 'hidden'
            }
          >
            {tray && chat.runOn ? (
              <div className="flex min-w-0 items-center [&_button]:min-w-0">
                {chat.runOn}
              </div>
            ) : null}
            <DirectoryPicker
              value={folder.value}
              color={folder.color}
              onChange={folder.onChange}
              locked={false}
              // Out of sight it takes no request, now or once it is back.
              disabled={locked || folder.pending || !tray}
              externalError={folder.error}
              openRequest={
                folderRequest?.part === 'folder' ? folderRequest.seq : undefined
              }
              defaultDir={folder.fallback}
              worktrees={folder.worktrees}
              noProject={folder.noProject}
              triggerAppearance="chip"
              popoverAlign="start"
              className={
                stash.rows.length > 0
                  ? 'min-w-16'
                  : 'min-w-0 max-w-[55%] shrink-0'
              }
            />
            <div data-project-controls="" className="contents">
              {workers.projectControls}
            </div>
            {tray && folder.error ? (
              <span
                role="status"
                title={folder.error}
                className="min-w-0 truncate text-warn"
              >
                {folder.error}
              </span>
            ) : null}
          </div>
          <StashBadge stash={stash} />
        </div>
      ) : null}
      <div className="relative">
        <ComposerMenu
          ref={menuRef}
          editor={editor}
          frameRef={cardRef}
          harness={chat.harness}
          compact={capabilities.compact}
          commands={{ ...host.commands, slash }}
          secrets={secrets}
          files={files}
          onNotice={state.say}
        />
        <SkillPhraseCard editor={editor} openFile={openFile} />
        <StashStatus stash={stash} />
        {stash.open ? (
          <StashList
            stash={stash}
            shellRef={shellRef}
            frameRef={cardRef}
            inDraft={state.hasContent}
          />
        ) : null}
        <div
          ref={cardRef}
          data-suggestion-room={suggestionRoom || undefined}
          className={cn(
            'composer-card relative',
            composerCardClass,
            prompt.at !== 'none' && 'composer-prompt-frame',
            dragging && 'ring-3 ring-ring/50',
          )}
        >
          {dragging ? (
            <p className="border-b border-border px-3 py-2 text-center text-xs text-ink-faint">
              {dragging === 'chat'
                ? 'Drop to mention this chat'
                : `Drop to attach, up to ${formatMegabytes(MAX_ATTACHMENT_BYTES)} each`}
            </p>
          ) : state.notice ? (
            <div
              role="alert"
              className="flex items-start gap-2 border-b border-border py-1.5 pr-1.5 pl-3 text-sm text-ink"
            >
              <TriangleAlert
                aria-hidden
                className="mt-1 size-4 shrink-0 text-warn"
              />
              <p className="min-w-0 flex-1 py-0.5 text-pretty">
                {state.notice}
              </p>
              <IconButton
                label="Dismiss notice"
                tooltip={false}
                size="sm"
                onClick={state.dismissNotice}
              >
                <X aria-hidden />
              </IconButton>
            </div>
          ) : null}
          {chat.header}
          {pastedKeys.strip}
          {/* The editor keeps its place in both layouts, or it would start
              over when a phone is turned. */}
          <div className={oneRow ? 'flex items-end gap-1 p-1' : undefined}>
            {oneRow ? settingsButton : null}
            {oneRow ? permissionButton : null}
            <div
              ref={slotRef}
              className={cn('composer-editor-slot', oneRow && 'min-w-0 flex-1')}
            >
              {draftEditor}
              <UseSuggestion
                suggestion={suggestion}
                shown={!state.hasContent}
                accept={acceptSuggestion}
              />
            </div>
            {oneRow ? (
              // Room for the send lock's shackle: the card cuts off what
              // stands out of it.
              <span
                className="flex items-center gap-1 pt-1.5"
                onPointerDown={keepCaret}
              >
                {sendButton}
              </span>
            ) : (
              <div
                className={cn(
                  'flex min-w-0 items-center gap-1 px-2 pb-2',
                  // The desktop's controls fold to icons as the pane narrows.
                  phone
                    ? 'composer-mobile-toolbar'
                    : 'composer-desktop-toolbar',
                )}
                onPointerDown={phone ? keepCaret : undefined}
              >
                {phone ? (
                  settingsButton
                ) : capabilities.attachments ? (
                  <AttachmentButton
                    onAttach={state.attach}
                    disabled={state.blocked}
                  />
                ) : null}
                {!phone && mountsMenu ? settings : null}
                {phone ? permissionButton : null}
                {tray || !chat.runOn ? null : (
                  <Fold name="controls">{chat.runOn}</Fold>
                )}
                {modelPicker}
                {!phone && workers.controls ? (
                  <Fold name="controls">{workers.controls}</Fold>
                ) : null}
                {agentPicker ? <Fold name="agent">{agentPicker}</Fold> : null}
                {!phone && memory.shown && memory.bank !== null ? (
                  <Fold name="memory">
                    <BankPicker
                      value={memory.bank}
                      onChange={(bank) => {
                        memory.onChange(bank)
                        // This button goes with its bank: on to the options,
                        // which list the memory too.
                        if (bank === null)
                          requestAnimationFrame(() =>
                            shellRef.current
                              ?.querySelector<HTMLElement>(
                                '[aria-label="Chat options"]',
                              )
                              ?.focus(),
                          )
                      }}
                      disabled={locked}
                    />
                  </Fold>
                ) : null}
                {!phone && options.agent ? (
                  <Fold name="agent-options">
                    <AgentOptionsMenu
                      options={options.agent}
                      running={send.streaming}
                      permissionMode={
                        options.permissions.shown &&
                        !options.permissions.loading
                          ? (options.permissions.mode ?? null)
                          : null
                      }
                      disabled={chat.blocked}
                    />
                  </Fold>
                ) : null}
                {!phone && options.permissions.note ? (
                  <Fold name="permission-note">
                    <PermissionNotePill note={options.permissions.note} />
                  </Fold>
                ) : !phone && permissionModeDecides ? (
                  <Fold name="permissions">
                    <PermissionModePicker
                      value={options.permissions.mode}
                      onChange={options.permissions.onChange}
                      lockedReason={options.permissions.locked}
                      disabled={locked}
                      loading={options.permissions.loading}
                    />
                  </Fold>
                ) : null}
                <span className="ml-auto flex shrink-0 items-center gap-1">
                  <ComposerSendingContext.Provider value={sending}>
                    {workers.actions}
                  </ComposerSendingContext.Provider>
                  {sendButton}
                </span>
              </div>
            )}
          </div>
        </div>
      </div>
      {chat.showSuggestions && !state.blocked && !send.streaming ? (
        chat.renderSuggestions ? (
          chat.renderSuggestions({
            dormant: state.hasContent,
            fill: fillFromSuggestion,
          })
        ) : (
          <StarterPrompts
            dormant={state.hasContent}
            onPick={fillFromSuggestion}
          />
        )
      ) : null}
      <input
        ref={fileInputRef}
        type="file"
        multiple
        hidden
        onChange={(event) => {
          void state.attachFiles(Array.from(event.target.files ?? []))
          event.target.value = ''
        }}
      />
      {phone ? settings : null}
    </div>
  )
}
