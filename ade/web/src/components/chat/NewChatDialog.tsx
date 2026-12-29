import { CornerDownLeft, Maximize2 } from '@iii-workers/icons'
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from 'react'
import type { NewChatStart as ChatSeed } from '@/components/projects/AskProject'
import { Button } from '@/components/shadcn/button'
import { Dialog, DialogContent, DialogTitle } from '@/components/shadcn/dialog'
import { IconButton } from '@/components/ui/IconButton'
import { useChatProjects } from '@/hooks/use-chat-projects'
import { useChatSettings } from '@/hooks/use-chat-settings'
import { useNewChatStart } from '@/hooks/use-new-chat-start'
import { attachmentsFromFiles } from '@/lib/attachments/from-files'
import { withOwnNames } from '@/lib/attachments/names'
import { getDefaultBackend } from '@/lib/backend'
import { recentFolderPaths } from '@/lib/backend/folders'
import { NO_PROJECT, projectOf } from '@/lib/backend/projects'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import { effectiveModel } from '@/lib/conversation-provider'
import { takesProfiles, useHarnessCatalog } from '@/lib/harnesses'
import { formatBinding } from '@/lib/keybindings/bindings'
import {
  atEffort,
  type ModelSelection,
  type NewChatStart,
} from '@/lib/new-chats'
import { isSendEvent, sendBinding, useSendKey } from '@/lib/send-key'
import {
  loadLastModel,
  loadLastThinkingLevel,
  subscribeLastModel,
} from '@/lib/storage'
import { useExtComposerActions } from '@/lib/ui-slots'
import { VOICE_ACTION_ID } from '@/lib/voice-setup'
import {
  type AgentProfileChangeOptions,
  type AgentProfileSnapshot,
  type Attachment,
  DEFAULT_THINKING_LEVEL,
  type ModelId,
  type ModelOption,
  type ThinkingLevel,
} from '@/types/chat'
import { AgentProfilePicker } from './AgentProfilePicker'
import { AttachmentButton } from './AttachmentButton'
import { AttachmentChip } from './AttachmentChip'
import { DefaultModelPicker, useSelectionNote } from './DefaultModelPicker'
import { DirectoryPicker } from './DirectoryPicker'
import { ModelPicker } from './ModelPicker'
import {
  DEFAULT_SYSTEM_PROMPT_STATE,
  type SystemPromptState,
} from './system-prompt-selection'
import { useProjectCloneBanner } from './useProjectCloneBanner'
import { VoiceSetupMic } from './VoiceSetupMic'

export interface NewChatDraft {
  text: string
  model: ModelId | null
  thinkingLevel: ThinkingLevel
  /**
   * On a harness with a model for new chats: that one, or the one picked in its
   * place. It counts instead of the two above.
   */
  start?: { from: NewChatStart; picked: boolean }
  workingDir: string | null
  /** The chat's name, when it is not to come from its first message. */
  title?: string
  /** "No project" was picked: the chat starts without a folder, and the
      last-used one is not filled in behind it. Beside a `workingDir`, that
      folder stays out of every project. */
  noProject?: boolean
  /** It goes on in `workingDir` as it is, and gets no worktree of its own. */
  keepFolder?: boolean
  /** It gets a worktree of its own from `workingDir`, whatever the settings say. */
  ownWorktree?: boolean
  /** The project it belongs to, when its folder does not say: a worktree
      lies outside the project's own. */
  projectId?: string
  /** The Directory agent profile to freeze onto the chat, if one is chosen. */
  agentProfile?: AgentProfileSnapshot
  systemPrompt: SystemPromptState
  /** Files attached in the dialog; they go out with the first message. */
  attachments: Attachment[]
}

interface NewChatDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  modelOptions: ModelOption[]
  catalogLoading: boolean
  /** The user pressed Create: start the chat and send this first message. */
  onCreate: (draft: NewChatDraft) => void
  /** Carry the dialog's choices into a blank chat, unsent, to finish there. */
  onOpenFull?: (draft: NewChatDraft) => void
  /** The project picked before the dialog opened, with what was pasted then. */
  start?: ChatSeed | null
}

/** The id an injected composer action (the voice worker's mic) is handed
 *  before the chat exists; dictation types into the focused field. */
const DIALOG_ACTION_SESSION = 'new-chat-dialog'

const offeredIds = (options: ModelOption[]) =>
  new Set(options.map((option) => option.id))

/** The model the dialog opens on: the last one used when it is still
 *  offered, else the first in the catalogue. */
function startingModel(options: ModelOption[]): ModelId | null {
  const offered = offeredIds(options)
  const last = loadLastModel(offered)
  if (last && offered.has(last)) return last
  return options[0]?.id ?? null
}

/**
 * New chat as one decision, Conductor-style: pick the project, say what to
 * work on, pick the model, press Create. The chat is created with the first
 * message already on its way, so the composer never shows an empty draft.
 *
 * Every row is a control the chat already has (the directory picker, the
 * agent profile picker and the model picker from the composer), so a choice
 * made here is the same choice the chat would have offered one step later.
 */
export function NewChatDialog({
  open,
  onOpenChange,
  modelOptions,
  catalogLoading,
  onCreate,
  onOpenFull,
  start: seed,
}: NewChatDialogProps) {
  const [text, setText] = useState('')
  const sendKey = useSendKey()
  // The send key's modifier caps (⌘, ⌥ or ⇧), shown ahead of the Enter cap.
  const sendModifiers = formatBinding(sendBinding(sendKey)).slice(0, -1)
  const [attachments, setAttachments] = useState<Attachment[]>([])
  // Only what the person or a profile picked. Without a pick, or while the
  // picked one is not offered, it is the starting model of the list as it is.
  // A profile may name its model without the provider.
  const [named, setModel] = useState<ModelId | null>(null)
  const pickedModel = named && effectiveModel({ model: named }, modelOptions)
  const readModel = () => startingModel(modelOptions)
  const last = useSyncExternalStore(subscribeLastModel, readModel, readModel)
  const model =
    pickedModel &&
    (modelOptions.length === 0 ||
      modelOptions.some((option) => option.id === pickedModel))
      ? pickedModel
      : last
  const [thinkingLevel, setThinkingLevel] = useState<ThinkingLevel>(
    DEFAULT_THINKING_LEVEL,
  )
  const [workingDir, setWorkingDir] = useState<string | null>(null)
  const [noProject, setNoProject] = useState(false)
  const [agentProfile, setAgentProfile] = useState<AgentProfileSnapshot>()
  const [systemPrompt, setSystemPrompt] = useState<SystemPromptState>(
    DEFAULT_SYSTEM_PROMPT_STATE,
  )
  const textareaRef = useRef<HTMLTextAreaElement>(null)
  // Files still being read, and the button pressed meanwhile: the draft
  // leaves once they are in it.
  const [reading, setReading] = useState(0)
  const [leaving, setLeaving] = useState<'create' | 'full' | null>(null)
  // The same, known at once: a press just as the last file arrives must not
  // send beside the one that waited.
  const waitingForFiles = useRef<'create' | 'full' | null>(null)
  const wait = (how: 'create' | 'full' | null) => {
    waitingForFiles.current = how
    setLeaving(how)
  }
  const opening = useRef(0)
  // It closes a moment after its draft has left: that goes once.
  const left = useRef(false)
  /** The files that could not be attached, by name. */
  const [unread, setUnread] = useState<string[]>([])
  const read = async (files: readonly File[]) => {
    const own = opening.current
    setReading((count) => count + 1)
    const results = await Promise.allSettled(
      files.map(async (file) => {
        // A chip needs no byte of most files: whether there are any shows here.
        await file.slice(0, 1).arrayBuffer()
        return attachmentsFromFiles([file])
      }),
    )
    // The dialog was closed: these belong to nothing any more.
    if (own !== opening.current) return
    const nameOf = (file: File) => file.name || 'the pasted file'
    const failed = files.filter((_, i) => results[i].status === 'rejected')
    // To go on without them is for the person to say, with another press.
    if (failed.length > 0) wait(null)
    // A name stays until that file is attached after all.
    const tried = new Set(files.map(nameOf))
    setUnread((current) => [
      ...current.filter((name) => !tried.has(name)),
      ...new Set(failed.map(nameOf)),
    ])
    const found = results.flatMap((result) =>
      result.status === 'fulfilled' ? result.value : [],
    )
    setAttachments((current) => [...current, ...withOwnNames(found, current)])
    setReading((count) => count - 1)
  }
  // The model new chats start on, in whichever harness, until the person picks
  // another or an agent profile brings its own.
  const real = getDefaultBackend().id === 'real'
  const chatSettings = useChatSettings(real && open)
  const projects = useChatProjects(real && open)
  const catalog = useHarnessCatalog(useChatCapabilities(real && open).harnesses)
  /** The harness's last answer, and the folder it is for. */
  const [answer, setAnswer] = useState<{
    id: string
    start: NewChatStart | null
  } | null>(null)
  const [picked, setPicked] = useState<ModelSelection | null>(null)
  /** Chosen in the picker below before that: then it is theirs too. */
  const [touched, setTouched] = useState(false)
  const seat = useCallback(
    (id: string, start: NewChatStart | null) => setAnswer({ id, start }),
    [],
  )
  const unscoped = noProject && !workingDir
  const place = `folder:${workingDir ?? (unscoped ? NO_PROJECT : '')}`
  const asking = useNewChatStart({
    chat:
      open && !agentProfile?.model
        ? {
            id: place,
            root: workingDir ?? undefined,
            projectId: unscoped ? NO_PROJECT : undefined,
          }
        : null,
    settings: chatSettings,
    projects,
    catalog,
    seat,
  })
  const byDefault = answer?.id === place ? answer.start : null
  // Another harness may take no agent profiles, as in its chats.
  const profilesOn = ({ selection }: NewChatStart) =>
    takesProfiles(catalog, selection.harness)
  const level =
    byDefault && profilesOn(byDefault)
      ? agentProfile?.reasoningEffort
      : undefined
  const start: NewChatStart | null = agentProfile?.model
    ? null
    : picked
      ? { selection: picked }
      : byDefault && !touched
        ? {
            selection: level
              ? atEffort(byDefault.selection, level)
              : byDefault.selection,
          }
        : null
  // For a moment after opening: what it starts on is not known yet.
  const waiting = asking && !picked && !touched
  const withProfiles = !start || profilesOn(start)
  const why = useSelectionNote(start?.selection ?? null, catalog)

  // Each opening starts from the user's last choices, not from the
  // previous dialog's leftovers. Only an opening: a model list that is read
  // again meanwhile must not empty what is being written.
  // biome-ignore lint/correctness/useExhaustiveDependencies: see above.
  useEffect(() => {
    if (!open) {
      // Cleared on close, not on open: the picker's own default pick lands
      // while the dialog opens and must not be wiped behind it.
      setAgentProfile(undefined)
      setSystemPrompt(DEFAULT_SYSTEM_PROMPT_STATE)
      setModel(null)
      setPicked(null)
      setAnswer(null)
      setTouched(false)
      return
    }
    setText(seed?.text ?? '')
    setAttachments([])
    setReading(0)
    setUnread([])
    wait(null)
    left.current = false
    if (seed?.files.length) void read(seed.files)
    setThinkingLevel(
      loadLastThinkingLevel(offeredIds(modelOptions)) ?? DEFAULT_THINKING_LEVEL,
    )
    setNoProject(seed?.noProject ?? false)
    setWorkingDir(
      seed?.workingDir === undefined
        ? (recentFolderPaths()[0] ?? null)
        : seed.workingDir,
    )
    return () => {
      opening.current++
    }
  }, [open])

  // A profile brings its model and reasoning effort, as it does in the
  // composer; the pickers below still have the last word.
  const changeAgentProfile = (
    next: AgentProfileSnapshot | undefined,
    options?: AgentProfileChangeOptions,
  ) => {
    setAgentProfile(next)
    if (!next) return
    // What was picked stays, unless the profile brings a model of its own.
    const effort =
      next.reasoningEffort ??
      (options?.keepThinkingLevel ? undefined : DEFAULT_THINKING_LEVEL)
    setPicked((was) =>
      !was || next.model ? null : effort ? atEffort(was, effort) : was,
    )
    if (next.model) setModel(next.model)
    if (effort) setThinkingLevel(effort)
  }

  // The voice worker's mic (and any other injected composer action), the
  // same component the composer's toolbar mounts. Dictation types into the
  // field that had focus, so it lands in the prompt below.
  const extActions = useExtComposerActions()
  const actions = useMemo(() => {
    const nodes = [...extActions]
      .sort((a, b) => a.id.localeCompare(b.id))
      .map(({ id, render: Action }) => (
        <Action
          key={id}
          sessionId={DIALOG_ACTION_SESSION}
          isStreaming={false}
        />
      ))
    // No voice worker yet: the ADE's stand-in mic sets it up.
    if (!extActions.some((action) => action.id === VOICE_ACTION_ID)) {
      nodes.unshift(<VoiceSetupMic key="voice-setup" />)
    }
    return nodes
  }, [extActions])

  const draft = (): NewChatDraft => ({
    text: text.trim(),
    model,
    thinkingLevel,
    ...(start ? { start: { from: start, picked: picked !== null } } : {}),
    workingDir,
    ...(unscoped ? { noProject: true } : {}),
    agentProfile: withProfiles ? agentProfile : undefined,
    systemPrompt,
    attachments,
  })

  // As in a chat: a project that is still being cloned takes no message yet.
  const { projectCloneBanner, projectCloneSendBlockReason } =
    useProjectCloneBanner(
      open ? projectOf(workingDir, projects.projects) : null,
    )
  const ready =
    text.trim().length > 0 && !waiting && projectCloneSendBlockReason === null
  const leave = (how: 'create' | 'full') => {
    if (!open || left.current || (how === 'create' && !ready)) return
    if (reading > 0) {
      wait(how)
      return
    }
    wait(null)
    left.current = true
    if (how === 'create') onCreate(draft())
    else onOpenFull?.(draft())
    onOpenChange(false)
  }
  useEffect(() => {
    const how = waitingForFiles.current
    if (how === null || reading > 0) return
    wait(null)
    leave(how)
  })

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        aria-describedby={undefined}
        className="flex w-[min(56rem,calc(100vw-2rem))] max-w-none [--dialog-max-width:none] flex-col gap-0 overflow-visible bg-dialog-surface p-0 font-inter text-foreground ring-1 ring-dialog-edge"
        initialFocus={textareaRef}
      >
        <DialogTitle className="sr-only">New chat</DialogTitle>

        {/* Where: the project the chat works in, as a dropdown chip in the
 corner. The caret and the tooltip say it can be changed; the
 path lives in the tooltip so the chip stays one word wide. */}
        <div className="flex h-12 items-center gap-2 border-b border-border pr-12 pl-2">
          <DirectoryPicker
            value={workingDir}
            onChange={(dir) => {
              setNoProject(false)
              setWorkingDir(dir)
            }}
            noProject={{
              selected: noProject,
              onSelect: () => {
                setNoProject(true)
                setWorkingDir(null)
              },
            }}
            triggerAppearance="chip"
            emptyLabel="Choose folder"
            popoverAlign="start"
            className="max-w-[min(20rem,60vw)]"
          />
          {/* The way out to the full composer, beside the close button:
 what is typed and chosen here comes along, unsent. */}
          {onOpenFull ? (
            <IconButton
              label="Open as a full chat"
              tooltipSide="bottom"
              disabled={waiting}
              onClick={() => leave('full')}
              className="ml-auto"
            >
              <Maximize2 className="size-4" aria-hidden />
            </IconButton>
          ) : null}
        </div>

        {/* What: the first message. The Settings send key sends (Enter by
 default); every other Enter breaks a line natively. */}
        <textarea
          ref={textareaRef}
          name="new-chat-prompt"
          aria-label="What do you want to work on?"
          placeholder="What do you want to work on?"
          value={text}
          onChange={(event) => setText(event.currentTarget.value)}
          onKeyDown={(event) => {
            if (event.nativeEvent.isComposing) return
            if (isSendEvent(sendKey, event)) {
              event.preventDefault()
              // A key held down is one press: it says yes to nothing that
              // came up since.
              if (!event.repeat) leave('create')
            }
          }}
          // A pasted screenshot or file attaches, as it does in the composer.
          onPaste={(event) => {
            const files = Array.from(event.clipboardData.files)
            if (files.length === 0) return
            event.preventDefault()
            void read(files)
          }}
          rows={6}
          className="min-h-44 w-full resize-none bg-transparent px-4 py-3 text-sm leading-6 text-foreground outline-none placeholder:text-ink-ghost"
        />

        {attachments.length > 0 ? (
          <ul
            aria-label="Attachments"
            className="flex flex-wrap gap-1.5 px-4 pb-2"
          >
            {attachments.map((attachment) => (
              <li key={attachment.id}>
                <AttachmentChip
                  attachment={attachment}
                  appearance="composer"
                  onRemove={(id) =>
                    setAttachments((current) =>
                      current.filter((item) => item.id !== id),
                    )
                  }
                />
              </li>
            ))}
          </ul>
        ) : null}

        {unread.length > 0 ? (
          <p role="alert" className="px-4 pb-2 text-xs text-alert">
            {`Couldn't read ${unread.join(', ')}, so ${
              unread.length === 1 ? "it isn't" : "they aren't"
            } attached. Attach ${
              unread.length === 1 ? 'it' : 'them'
            } again, or go on without.`}
          </p>
        ) : null}

        {projectCloneBanner ? (
          <div className="px-3">{projectCloneBanner}</div>
        ) : null}

        {/* How: the model, then the agent profile (the composer's order);
 then the composer's own tools — the mic, attach — and the one
 action. The row is the recording bar's containing block. */}
        <div className="new-chat-dialog-toolbar relative flex h-14 items-center justify-between gap-3 px-3">
          <div className="flex min-w-0 items-center gap-1">
            {start ? (
              <DefaultModelPicker
                selection={start.selection}
                onChange={setPicked}
                catalog={catalog}
                note={why}
                triggerAppearance="subtle"
                className="min-w-0 max-w-[18rem]"
              />
            ) : (
              <ModelPicker
                value={model}
                options={modelOptions}
                thinkingLevel={thinkingLevel}
                onChange={(next, level) => {
                  setTouched(true)
                  setModel(next)
                  if (level !== undefined) setThinkingLevel(level)
                }}
                onThinkingLevelChange={(next) => {
                  setTouched(true)
                  setThinkingLevel(next)
                }}
                loading={catalogLoading}
                showRefresh={false}
                triggerAppearance="subtle"
                className="min-w-0 max-w-[18rem]"
              />
            )}
            {withProfiles ? (
              <AgentProfilePicker
                systemPrompt={systemPrompt}
                onSystemPromptChange={setSystemPrompt}
                agentProfile={agentProfile}
                onAgentProfileChange={changeAgentProfile}
                preselectDefaultAgent
              />
            ) : null}
          </div>
          <div className="flex shrink-0 items-center gap-1">
            {actions}
            <AttachmentButton
              onFiles={(files) => {
                void read(files)
                textareaRef.current?.focus()
              }}
            />
            <Button
              type="button"
              onClick={() => leave('create')}
              disabled={!ready || leaving !== null}
              className="ml-1 pointer-fine:pr-1.5"
            >
              Create
              {/* The send-key cap rides on the primary fill in its own ink. An
                  on-screen keyboard has no such key. */}
              <span
                aria-hidden
                className="hidden h-5 min-w-5 items-center justify-center gap-0.5 rounded-md pointer-fine:inline-flex bg-primary-foreground/15 px-0.5 text-xs text-primary-foreground/80"
              >
                {sendModifiers.map((cap) => (
                  <span key={cap}>{cap}</span>
                ))}
                <CornerDownLeft className="size-4" />
              </span>
            </Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  )
}
