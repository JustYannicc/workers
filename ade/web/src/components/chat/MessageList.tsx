import { ChevronDown } from '@iii-workers/icons'
import { useVirtualizer } from '@tanstack/react-virtual'
import { AnimatePresence, motion } from 'motion/react'
import {
  type CSSProperties,
  Fragment,
  forwardRef,
  type ReactNode,
  type Ref,
  type SyntheticEvent,
  type TouchEvent,
  type UIEvent,
  useCallback,
  useContext,
  useEffect,
  useId,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type WheelEvent,
} from 'react'
import { flushSync } from 'react-dom'
import { callFailed } from '@/components/function-call/call-failed'
import { resultEnvelope } from '@/components/function-call/FunctionCallCard'
import {
  isObserveCall,
  ObserveRunCard,
} from '@/components/function-call/ObserveRunCard'
import {
  firstRendered,
  rawRedactor,
  useFunctionCallRenderers,
} from '@/components/function-call/renderer-registry'
import {
  collapsedTimelineActivities,
  type TimelineActivityGroupRow,
  timelineActivityPresentationKey,
} from '@/components/observer-activity/grouping'
import {
  type ObserverRegistration,
  registrationFromCall,
  registrationFromRow,
} from '@/components/observer-activity/model'
import { isChromiumMissingCall } from '@/components/onboarding/ChromiumMissingAction'
import type { FilesystemAccessAction } from '@/components/permissions/FilesystemAccessPrompt'
import { OrNoProjects } from '@/components/projects/NoProjectsHero'
import { ImageViewer } from '@/components/ui/ImageViewer'
import { JumpPill } from '@/components/ui/JumpPill'
import { Pressable } from '@/components/ui/Pressable'
import { useMediaQuery } from '@/hooks/use-media-query'
import { usePullHidesKeyboard } from '@/hooks/use-pull-hides-keyboard'
import { useStableCallback } from '@/hooks/use-stable-callback'
import { useBringsAnApp, useKeptAppPictures } from '@/lib/app-pictures'
import type { SessionObserverInfo } from '@/lib/backend/observers'
import type { HeldCall, HeldCallDecision } from '@/lib/backend/types'
import {
  isSummaryPrompt,
  SideChatQuotesContext,
  splitQuotedMessage,
} from '@/lib/chat-aside'
import { leavesOut, useChatDetail } from '@/lib/chat-detail'
import { useConversationsCtxOptional } from '@/lib/conversations-context'
import { useFoldUpdates } from '@/lib/fold-updates'
import {
  assistantCopyText,
  functionCallsByAssistant,
} from '@/lib/function-call-copy'
import { isShown } from '@/lib/is-shown'
import { KeptOpenContext, keptOpenIn, useKeptOpen } from '@/lib/kept-open'
import { HeadingAbove } from '@/lib/markdown'
import { copyMarkedMarkdown } from '@/lib/markdown-selection'
import { splitMessageBlocks } from '@/lib/message-blocks'
import { briefFunctions, briefOutput } from '@/lib/sessions/brief-rows'
import {
  entryIdOfMessage,
  notificationBindingId,
  observerFiredName,
} from '@/lib/sessions/entry-mapper'
import { withoutRepeatedStops } from '@/lib/sessions/turn-stopped'
import type { StartedByChat } from '@/lib/started-by'
import {
  assistantHeaderIds,
  changedFilesFromCalls,
  formatTurnDuration,
  type TurnTimes,
  turnDurationMs,
  turnTimes,
} from '@/lib/turn-summary'
import { useExtMessageBlockRenderers } from '@/lib/ui-slots'
import { cn } from '@/lib/utils'
import type {
  Conversation,
  FunctionCallMessage,
  Message as MessageType,
} from '@/types/chat'
import { useLiveBackgroundCalls } from './background/background-store'
import { timelineRows, withWholeBatchKeys } from './batch-keys'
import { ChatName } from './chat-name/ChatName'
import { withChecklistMarkers } from './checklist/checklist'
import { hasComposerHandoff } from './composer-handoff'
import type { WorktreePickerOptions } from './DirectoryPicker'
import { callFactsReader, needsResult, stepsLabel } from './detail-level'
import { EmptyState, type EmptyStateProps } from './EmptyState'
import { LetGoOfEndContext } from './FoldedText'
import { FoldLine } from './FoldLine'
import type { FindMarks } from './find/use-chat-find'
import { type ReturnFromFind, useFindMarks } from './find/use-find-marks'
import { imageZoomTarget } from './image-zoom-target'
import { KeptRow, later, useKept } from './kept-row'
import { Message, type SpawnTaskContext } from './Message'
import { ModelWaitingIndicator } from './ModelWaitingIndicator'
import { ObserverRollup } from './ObserverRollup'
import {
  type OffscreenQuestions,
  type QuestionJumps,
  questionCardNode,
  useOffscreenQuestions,
} from './question-jump'
import {
  actsInField,
  isReturning,
  isSidewaysWheel,
  scrollsList,
  useTailReturn,
} from './reader-scroll'
import {
  type ComposerSays,
  composerNames,
  ReplyHarnessContext,
} from './reply-harness'
import { createRowHeights } from './row-heights'
import { SavedChat, type SavedEnd } from './SavedChat'
import { withSentInPlace } from './sent-messages'
import { TimelineActivityTrail } from './TimelineActivityTrail'
import { type StepToTurn, TranscriptMinimap } from './TranscriptMinimap'
import {
  isAtTail,
  nextTailScrollTop,
  type PrependScrollMetrics,
  STOP_FOLLOWING,
  scrollTopAfterPrepend,
  TAIL_GLIDE_SETTLE_DISTANCE_PX,
  TAIL_REARM_DISTANCE_PX,
  type TailGlideWrite,
  type TailScrollState,
  tailDistanceFromBottom,
  tailScrollTarget,
  tailStateAfterScroll,
  wasTailGlideOverridden,
} from './tail-scroll'
import {
  agentMovedPast,
  type FlatTimelineRow,
  flattenTimelineRows,
  heldOffset,
  isHistoryPrepend,
  isLiveRow,
  isObserverFireRow,
  isOwnMessageRow,
  isProseRow,
  isWorkRow,
  measureRowSlot,
  observeNonEmptyRect,
  rowEntryIds,
  rowIndexByEntryId,
  rowSlot,
  rowsWithSpacers,
  spaceAbove,
  topLevelRowKey,
  useSelectedRowKeys,
  WINDOW_MIN_ROWS,
  WINDOW_OVERSCAN_ROWS,
  windowedRowIndexes,
} from './transcript-window'
import { createTurnFolds, type Fold } from './turn-folds'
import type { TurnVisualPhase } from './turn-visual-state'
import { createUpdateFolds } from './update-folds'
import { useCopyChat } from './use-copy-chat'
import { useDetailLevel } from './use-detail-level'
import { useFolds } from './use-folds'
import { type RowLanding, useJumpToRow } from './use-jump-to-row'
import { type StepToMessage, useMessageSteps } from './use-message-steps'
import { useOlderHold, useQuestionAbove } from './use-older-pages'
import { usePrintChat } from './use-print-chat'
import { useReadingPlace, useRememberedRow } from './use-reading-place'
import {
  ARRIVE_MS,
  isOpening,
  revealInList,
  useToolList,
} from './use-tool-list'
import './chat-motion.css'
import './print.css'
import './tool-group.css'

interface MessageListProps {
  messages: MessageType[]
  /**
   * False while an existing conversation is still loading its durable
   * transcript. Initializing content stays pinned instantly until this flips,
   * so opening a chat never glides through a partial history.
   */
  transcriptHydrated?: boolean
  /** The end of this chat from the last visit, to read meanwhile. */
  savedEnd?: SavedEnd | null
  /** Show the model-waiting indicator at the bottom while the agent is
 between visible outputs (after submit, or between fcall-end and the
 next turn's first token). */
  isThinking?: boolean
  /** Under-the-hood context shown in the waiting indicator (e.g. "dispatching
 zai::glm-5.2" or the session's status_reason). Falls back to "thinking…"
 when absent. */
  thinkingDetail?: string
  /** Stands where the waiting indicator does, while the chat is set up. */
  setupCard?: ReactNode
  /** The chat waits on the person (an open question card), not a model:
   the indicator holds still and shows no elapsed clock. */
  waitingOnPerson?: boolean
  /** Current protocol-derived phase; presence animations never own this. */
  turnVisualPhase?: TurnVisualPhase
  /** A Stop was pressed and the agent still works: the chat looks idle, but the turn isn't over yet. */
  stopping?: boolean
  /** User message that began the active turn; keeps elapsed time across gaps. */
  turnKey?: string
  density?: 'route' | 'dock'
  /** A chat beside another one. */
  /** A chat beside another one: no line map. */
  sideChat?: boolean
  /** Rendered at the top of the transcript scroller, above the messages, so
 it scrolls away with them instead of unmounting. When given it replaces
 the `EmptyState` on an empty transcript (landing demo); `null` asks for
 nothing there (a side chat, whose fork strip says what it is). */
  header?: ReactNode
  /** Who started the chat, when no person did: said where it begins. */
  startedBy?: string | StartedByChat
  /** What the chat does now, as its last lines (`WaitingRow`). They scroll with it. */
  now?: ReactNode
  /** The same in a word or two, for the button that jumps to the end. */
  nowSummary?: string | null
  /** What waits for the agent, at the very end. */
  queue?: ReactNode
  /** How many wait there: said on the way back down while they are out of sight. */
  queuedCount?: number
  onResolveApproval?: (
    sessionId: string,
    functionCallId: string,
    decision: 'allow' | 'deny',
    namespace?: string,
  ) => Promise<void>
  /** Answers the card of a call the harness holds itself. */
  onAnswerHeldCall?: (
    call: HeldCall,
    decision: HeldCallDecision,
  ) => Promise<void>
  onAlwaysAllow?: (
    sessionId: string,
    functionCallId: string,
    functionId: string,
    namespace?: string,
  ) => Promise<void>
  onResolveFilesystemAccess?: (
    sessionId: string,
    functionCallId: string,
    action: FilesystemAccessAction,
    namespace?: string,
  ) => Promise<void>
  onManageFilesystemAccess?: () => void
  /** Open the model/provider picker from the empty provider state. */
  onConfigureProvider?: () => void
  /** The chat's harness brings its own model list (not iii's): the empty
   *  state then never asks for an iii provider. */
  ownModelList?: boolean
  /** Current child-session identity shown by direct spawn seed messages. */
  spawnContext?: SpawnTaskContext
  /** Session agent profile name shown on assistant message headers. */
  agentName?: string
  /**
   * The conversation's session id, handed to user-message chips so a stored
   * attachment can be downloaded. Optional: showcase and fixture surfaces
   * have no session store behind them.
   */
  sessionId?: string
  workingDir?: string | null
  onWorkingDirChange?: (next: string) => void
  workingDirError?: string | null
  defaultWorkingDir?: string | null
  worktreePicker?: WorktreePickerOptions
  workingDirNoProject?: EmptyStateProps['workingDirNoProject']
  workingDirPending?: boolean
  /** The chat has nothing in it yet and is the person's to start. */
  welcome?: boolean
  /**
   * Render every function-call card (and group) already expanded. Off in the
   * product, where a turn's calls collapse to one line each; on for showcase
   * surfaces whose whole point is the result renderers.
   */
  defaultOpenCalls?: boolean
  /**
   * Whether a finished turn's steps go behind one line ("Worked for 9s"), and
   * replaced updates behind another where the setting says so. Off
   * where the steps are what is shown, as with `defaultOpenCalls`.
   */
  foldTurns?: boolean
  /** Observer rows by observer id, for observer-fired card detail. */
  observersById?: ReadonlyMap<string, SessionObserverInfo>
  /**
   * External landing request (trace → "go to message"): once this row's node
   * exists, the list centers it, flashes it, and calls
   * `onFocusMessageHandled` so the owner can consume the request. A target
   * hidden behind a collapsed activity group is revealed first.
   */
  focusMessageId?: string | null
  onFocusMessageHandled?: () => void
  /** What "find in chat" looks for: marked in every drawn row, the active hit
   *  in view. */
  findMarks?: FindMarks | null
  /** Its bar is open. */
  finding?: boolean
  returnFromFindRef?: Ref<ReturnFromFind>
  /**
   * Question cards (`harness::ask`) that still wait on the person, as
   * message ids, oldest first. Their rows stay mounted, and the list
   * reports which are out of view (`onQuestionsOffscreen`).
   */
  awaitingQuestionIds?: readonly string[]
  /**
   * Called when the waiting cards out of view change, with the jumps that
   * centre a card and focus its first answer control: `next` walks the
   * waiting cards in order (wrapping), `jumpTo` lands on one. The owner
   * shows the notice (by the composer, not over the transcript).
   */
  onQuestionsOffscreen?: (
    offscreen: OffscreenQuestions,
    jumps: QuestionJumps,
  ) => void
  /**
   * Where the loaded window ends at the top (`Conversation.history`). Drives
   * the status row above the first message and the upward infinite scroll:
   * while `hasMore`, a sentinel entering the viewport asks `onLoadOlder` for
   * the page above. Absent on surfaces that hold the whole transcript.
   */
  history?: Conversation['history']
  onLoadOlder?: () => void
  /**
   * The composer under the list. Absent where there is none (a read-only
   * chat): then the first reply names who wrote it.
   */
  composer?: ComposerSays
  /**
   * Fetch whole entries for placeholder calls a paged read left behind, so a
   * group can show them when expanded, a single card can show them when
   * opened, or a renderer that wants the call visible while collapsed can
   * draw it. May resolve to whether the read succeeded, so an open card can
   * show a failure instead of a skeleton. `closed`: for rows that stay closed,
   * a long result may come as its brief.
   */
  onLoadActivityEntries?: (
    entryIds: string[],
    opts?: { closed?: boolean },
  ) => Promise<boolean> | undefined
  /**
   * Open the side panel's section that lists the observers: its own, or the
   * worker's that shows them. Given, a run of observer events shows as an eye
   * and a count that opens it, not an inline group.
   */
  onShowObservers?: (section: string) => void
  /** Moves the focus to the next or previous message, mounted or not. */
  stepRef?: Ref<StepToMessage>
  turnStepRef?: Ref<StepToTurn>
  /** To the end, and follow it: what a person sends has to be seen. Called
   *  right before the message is added, which then lands as in any chat. */
  followEndRef?: Ref<() => void>
}

const ACTIVITY_RESULT_DWELL_MS = 250
const NO_QUESTIONS: readonly string[] = []
const NO_FOLDS: readonly Fold[] = []
const TEXT_BOX = '[contenteditable="true"], textarea, input'

/**
 * How far above the viewport the top sentinel counts as "reached". A page is
 * requested before the reader hits the edge, so the row they are heading for
 * is usually there by the time they arrive.
 */
const OLDER_PAGE_ROOT_MARGIN = '600px 0px 0px 0px'
/** No content resize for this long after hydration = the open has settled. */
const OPEN_SETTLE_QUIET_MS = 120
/** Reveal no later than this after hydration, settled or not. */
const OPEN_SETTLE_MAX_MS = 800
/** How long a landed row flashes (chat-projects §1.3.6). */
const JUMP_FLASH_MS = 1200
/** How long after a jump to the latest message the tail is pinned by direct
 *  writes while the rows it landed on mount and measure. */
const JUMP_LANDING_MS = 600
/** The same after a picture arrived, until it is drawn at its size. */
const PICTURE_LANDING_MS = 100

/** A fast open shows nothing rather than a flash of the loading line. */
const OPEN_INDICATOR_DELAY_MS = 150
const HISTORY_EDGE_BUTTON_CLASS =
  'cursor-pointer underline decoration-dotted underline-offset-2 hover:text-ink'

/**
 * Transcript entry ids a placeholder row needs fetched: its own entry and,
 * when the read named it, the result entry. A fallback row whose id IS the
 * result entry asks for that one entry.
 */
export function unloadedEntryIds(
  rows: readonly FunctionCallMessage[],
): string[] {
  const ids = new Set<string>()
  for (const row of rows) {
    if (!row.unloaded) continue
    ids.add(entryIdOfMessage(row.id))
    if (row.resultEntryId) ids.add(row.resultEntryId)
  }
  return [...ids]
}

/**
 * Keys whose rows were appended live since the last commit: only those get
 * the appear animation. A key is live when it is new AND sits after the
 * newest previously known key that still exists. Anything new BEFORE that
 * anchor was inserted into history: an older page prepended by the reader
 * scrolling up, or a placeholder swapped for its whole entry. Animating
 * those made every page-up look like a burst of fresh messages.
 */
export function liveAppendedKeys(
  previousKeys: readonly string[],
  keys: readonly string[],
): Set<string> {
  const known = new Set(previousKeys)
  let anchor = -1
  for (let i = previousKeys.length - 1; i >= 0 && anchor === -1; i--) {
    anchor = keys.indexOf(previousKeys[i])
  }
  return new Set(keys.filter((key, index) => index > anchor && !known.has(key)))
}

function useLiveEntryKeys(
  keys: readonly string[],
  transcriptHydrated: boolean,
): ReadonlySet<string> {
  const signature = keys.join('\u0000')
  // biome-ignore lint/correctness/useExhaustiveDependencies: the primitive signature is the list's semantic identity.
  const stableKeys = useMemo(() => keys, [signature])
  const previousKeysRef = useRef<readonly string[]>(stableKeys)
  const wasHydratedRef = useRef(transcriptHydrated)
  const animate = transcriptHydrated && wasHydratedRef.current
  const liveKeys: ReadonlySet<string> = animate
    ? liveAppendedKeys(previousKeysRef.current, stableKeys)
    : new Set()

  useLayoutEffect(() => {
    previousKeysRef.current = stableKeys
    wasHydratedRef.current = transcriptHydrated
  }, [stableKeys, transcriptHydrated])

  return liveKeys
}

const touchPoint = ({ touches }: TouchEvent<HTMLElement>) =>
  touches[0] ? { x: touches[0].clientX, y: touches[0].clientY } : null

interface LiveTimelineRowProps {
  children: ReactNode
  messageRow: string
  animate: boolean
  staggerIndex?: number
  className?: string
  /** A transcript-level row: how the window measures it and finds its index. */
  rowRef?: Ref<HTMLDivElement>
  rowIndex?: number
  /** Its fold has just closed: it gives its height back and is gone. */
  leaving?: boolean
  /** Sibling spacing, from the row model: the neighbor may not be mounted. */
  space?: number
  /** A reply with calls or a thought right under it. */
  goesOn?: boolean
  /** The person's own message, with another one of theirs next to it. */
  afterOwn?: boolean
  beforeOwn?: boolean
  /** Under the line of a fold. */
  afterFold?: boolean
  afterObserverFire?: boolean
}

function LiveTimelineRow({
  children,
  messageRow,
  animate,
  staggerIndex = 0,
  className,
  rowRef,
  rowIndex,
  space,
  goesOn,
  afterOwn,
  beforeOwn,
  leaving,
  afterFold,
  afterObserverFire,
}: LiveTimelineRowProps) {
  const [present, setPresent] = useState(!animate)

  useLayoutEffect(() => {
    if (!animate) {
      setPresent(true)
      return
    }
    const frame = requestAnimationFrame(() => setPresent(true))
    return () => cancelAnimationFrame(frame)
  }, [animate])

  return (
    <div
      ref={rowRef}
      data-index={rowIndex}
      data-space-above={space}
      data-goes-on={goesOn ? '' : undefined}
      data-after-own={afterOwn ? '' : undefined}
      data-before-own={beforeOwn ? '' : undefined}
      data-leaving={leaving ? '' : undefined}
      inert={leaving ? true : undefined}
      data-after-fold={afterFold ? '' : undefined}
      data-after-observer-fire={afterObserverFire ? '' : undefined}
      data-message-row={messageRow}
      data-presence={present ? 'present' : 'entering'}
      className={cn('chat-live-row', className)}
      style={
        {
          '--chat-entry-delay': `${Math.min(staggerIndex, 4) * 40}ms`,
          '--space-above': space === undefined ? undefined : `${space}rem`,
        } as CSSProperties
      }
    >
      {/* The chat's name is an h2, and who speaks an h3. */}
      <HeadingAbove.Provider value={3}>{children}</HeadingAbove.Provider>
    </div>
  )
}

/**
 * Pull `observer_id` out of a `harness::observe` output. Outputs arrive as
 * the `{ content: [{text}], details }` result envelope (see
 * functionResultOutput); the id lives in a JSON text block — bare
 * objects/strings are handled too.
 */
export function observerIdOf(output: unknown): string | null {
  return observeResultOf(output).observerId ?? null
}

function observeResultOf(output: unknown): {
  observerId?: string
  once?: boolean
  note?: string
} {
  const parseObserveResult = (
    v: unknown,
  ): { observerId?: string; once?: boolean; note?: string } => {
    if (typeof v === 'string') {
      try {
        return parseObserveResult(JSON.parse(v))
      } catch {
        return {}
      }
    }
    if (!v || typeof v !== 'object' || Array.isArray(v)) return {}
    const record = v as Record<string, unknown>
    return {
      ...(typeof record.observer_id === 'string'
        ? { observerId: record.observer_id }
        : {}),
      ...(typeof record.once === 'boolean' ? { once: record.once } : {}),
      ...(typeof record.note === 'string' ? { note: record.note } : {}),
    }
  }
  const envelope = resultEnvelope(output)
  if (envelope) {
    for (const text of envelope.texts) {
      const result = parseObserveResult(text)
      if (result.observerId) return result
    }
    return parseObserveResult(envelope.details)
  }
  return parseObserveResult(output)
}

/**
 * Registration detail per message id, for observer-fired notices AND the
 * notification deliveries their observers produce. Two-tier per
 * observer: the harness's live/seen observer row when available, else
 * recovered from the transcript — the `harness::observe` call whose result
 * carries the same observer id (its input IS the registration).
 * Notifications correlate by the observer id carried by their trusted origin
 * or recovered from the current/legacy deterministic entry id, with a
 * name-match fallback only for older records. Resolution is order-independent:
 * notifying an idle session appends the notification before its fire record.
 */
export function resolveRegistrations(
  messages: MessageType[],
  observersById?: ReadonlyMap<string, SessionObserverInfo>,
): Map<string, ObserverRegistration> {
  const fromCalls = new Map<string, ObserverRegistration>()
  const notifyFireByName = new Map<string, string>()
  for (const m of messages) {
    if (m.role === 'function-call' && m.functionId === 'harness::observe') {
      const result = observeResultOf(m.output)
      const observerId = result.observerId
      if (observerId && m.input !== undefined) {
        fromCalls.set(
          observerId,
          registrationFromCall({
            id: m.id,
            input: m.input,
            observerId,
            effectiveOnce: result.once,
            note: result.note,
          }),
        )
      }
    } else if (
      m.role === 'system' &&
      m.kind === 'observer-fired' &&
      m.observer
    ) {
      const t = m.observer
      if (!t.target || t.target === 'notify' || t.target === 'harness::send')
        notifyFireByName.set(observerFiredName(t), t.observer_id)
    }
  }
  const regFor = (observerId: string): ObserverRegistration | undefined => {
    const row = observersById?.get(observerId)
    const fromCall = fromCalls.get(observerId)
    // A post-reload ghost row is reconstructed from the activity record. Even
    // when that record carries args and filters, it does not retain
    // registration-only conditions or lifecycle limits; the transcript call
    // is richer. The activity record still overlays its current source/state
    // in the card.
    if (row?.fired && fromCall) return fromCall
    if (row && (row.args !== undefined || row.filters !== undefined)) {
      return registrationFromRow(row)
    }
    return fromCall ?? (row ? registrationFromRow(row) : undefined)
  }
  const out = new Map<string, ObserverRegistration>()
  for (const m of messages) {
    if (m.role === 'system' && m.kind === 'observer-fired' && m.observer) {
      const t = m.observer
      const reg =
        regFor(t.observer_id) ??
        (t.function_id
          ? registrationFromCall({
              id: `observer-registration:${t.observer_id}`,
              observerId: t.observer_id,
              effectiveOnce: t.once,
              input: {
                function_id: t.function_id,
                args: t.args,
                filters: t.filters,
                label: t.label,
                action: t.action,
                target:
                  t.target &&
                  t.target !== 'notify' &&
                  t.target !== 'harness::send'
                    ? { function_id: t.target }
                    : undefined,
              },
            })
          : undefined)
      if (reg) out.set(m.id, reg)
    } else if (m.role === 'user' && m.notification) {
      const fromId = m.observerId ?? notificationBindingId(m.id)
      const name = /^\[notification\]\s*([^:]+):/.exec(m.content)?.[1]?.trim()
      const fromName = name ? notifyFireByName.get(name) : undefined
      // Some legacy `e_notify_*` ids append an ordinal that is impossible to
      // distinguish from an underscore inside the observer id. Trust an id
      // only when it resolves; otherwise retain the historical name match.
      const reg =
        (fromId ? regFor(fromId) : undefined) ??
        (fromName ? regFor(fromName) : undefined)
      if (reg) out.set(m.id, reg)
    }
  }
  return out
}

/** The offset that puts a row in the middle of the view, if there is room. */
function centeredTop(container: HTMLElement, node: HTMLElement): number {
  const { top, height } = node.getBoundingClientRect()
  return Math.max(
    0,
    container.scrollTop +
      top -
      container.getBoundingClientRect().top -
      (container.clientHeight - height) / 2,
  )
}

/** A message or a reply; not a slash command's row, which no turn follows. */
function isTurnText(m: MessageType): boolean {
  return m.role === 'assistant' || (m.role === 'user' && !m.command)
}

export function MessageList({
  messages: rawMessages,
  transcriptHydrated = true,
  savedEnd,
  isThinking: betweenSteps,
  thinkingDetail,
  setupCard,
  waitingOnPerson = false,
  turnVisualPhase = 'idle',
  stopping = false,
  turnKey,
  density = 'route',
  sideChat = false,
  turnStepRef,
  header,
  startedBy,
  now,
  nowSummary = null,
  queue,
  queuedCount = 0,
  onResolveApproval,
  onAlwaysAllow,
  onAnswerHeldCall,
  onResolveFilesystemAccess,
  onManageFilesystemAccess,
  onConfigureProvider,
  ownModelList,
  spawnContext,
  agentName,
  sessionId,
  workingDir,
  onWorkingDirChange,
  workingDirError,
  defaultWorkingDir,
  worktreePicker,
  workingDirNoProject,
  workingDirPending,
  welcome,
  defaultOpenCalls,
  foldTurns = !defaultOpenCalls,
  observersById,
  focusMessageId,
  onFocusMessageHandled,
  findMarks = null,
  finding = false,
  returnFromFindRef,
  awaitingQuestionIds = NO_QUESTIONS,
  onQuestionsOffscreen,
  history,
  onLoadOlder,
  composer,
  onLoadActivityEntries,
  onShowObservers,
  stepRef,
  followEndRef,
}: MessageListProps) {
  const containerRef = useRef<HTMLElement>(null)
  const pullsKeyboardAway = usePullHidesKeyboard(containerRef)
  const contentRef = useRef<HTMLDivElement>(null)
  const topSentinelRef = useRef<HTMLDivElement>(null)
  const didInitialScrollRef = useRef(false)
  const animationFrameRef = useRef<number | null>(null)
  const lastAnimationTimeRef = useRef<number | null>(null)
  // Where the tail glide's last step left the list, to catch the browser
  // putting it back; set means this list follows by direct writes instead.
  const lastGlideWriteRef = useRef<TailGlideWrite | null>(null)
  const glideOverriddenRef = useRef(false)
  /** Until this time (performance.now()) the tail is pinned by direct
   *  writes, not glided to: a jump to the latest message lands at once and
   *  stays down while the rows it landed on mount and measure. */
  const landingUntilRef = useRef(0)
  const lastScrollTopRef = useRef(0)
  /** Where a smooth jump of ours is going, until something moves the list away
   *  from there or writes an offset, which ends it. */
  const glideTargetRef = useRef<number | null>(null)
  const lastTouchRef = useRef<{ x: number; y: number } | null>(null)
  // A mouse button held on the list: a scrollbar drag or a selection
  // auto-scroll is the one upward scroll that reaches handleScroll with no
  // wheel, touch or key event of its own.
  const mouseHeldRef = useRef(false)
  const tailStateRef = useRef<TailScrollState>('initializing')
  const [tailState, setTailState] = useState<TailScrollState>('initializing')
  // Any content image in the transcript opens in the viewer on click,
  // whichever renderer produced it; controls keep their own behaviour.
  const [zoomedImage, setZoomedImage] = useState<{
    src: string
    alt: string
  } | null>(null)

  const reducedMotion = useMediaQuery('(prefers-reduced-motion: reduce)')
  const reducedMotionRef = useRef(reducedMotion)
  reducedMotionRef.current = reducedMotion

  // Every reader below sees the one list: todo calls folded into their
  // notices (the checklist strip above the composer shows the list itself),
  // and each sent message in the place of its call.
  const allMessages = useMemo(
    () =>
      withSentInPlace(withChecklistMarkers(withoutRepeatedStops(rawMessages))),
    [rawMessages],
  )
  const renderers = useFunctionCallRenderers()
  const knownRowKeysRef = useRef<ReadonlySet<string>>(new Set())
  const allTimeline = useMemo(() => timelineRows(allMessages), [allMessages])
  const allRows = useMemo(
    () => flattenTimelineRows(allTimeline, knownRowKeysRef.current),
    [allTimeline],
  )
  const isDisplay = useMemo(() => {
    const display = new Map<string, boolean>()
    return (functionId: string) => {
      let claimed = display.get(functionId)
      if (claimed === undefined) {
        claimed = renderers.some(
          (renderer) =>
            renderer.isMatch(functionId) && renderer.metadata?.display === true,
        )
        display.set(functionId, claimed)
      }
      return claimed
    }
  }, [renderers])
  const liveBackgroundCalls = useLiveBackgroundCalls()
  const bringsAnApp = useBringsAnApp()
  const factsOf = useMemo(
    () => callFactsReader(renderers, bringsAnApp),
    [renderers, bringsAnApp],
  )
  const keepsInSight = useCallback(
    (call: FunctionCallMessage) => {
      if (
        call.functionCallId !== undefined &&
        liveBackgroundCalls.has(call.functionCallId)
      ) {
        return true
      }
      return (
        factsOf(call).display !== null ||
        // It offers to install what was missing.
        isChromiumMissingCall(call.functionId, call.output)
      )
    },
    [liveBackgroundCalls, factsOf],
  )
  const idle = turnVisualPhase === 'idle' && !stopping
  const [turnFolds] = useState(createTurnFolds)
  const detail = useChatDetail()
  const foldsTurns = foldTurns && detail !== 'all'
  const turnLines = useMemo(
    () => (foldsTurns ? turnFolds(allRows, { idle, keepsInSight }) : NO_FOLDS),
    [foldsTurns, turnFolds, allRows, idle, keepsInSight],
  )
  // A turn that ends under a level gets its line, and the line stands for calls
  // the level had left out. While somebody reads further up it waits, so that
  // nothing moves there. A turn that comes with an older page has it at once.
  const leveled = leavesOut(detail)
  const isReading = leveled && tailState === 'paused'
  const drawnRef = useRef<{
    lines: ReadonlySet<string>
    messages: ReadonlySet<string>
  }>({ lines: new Set(), messages: new Set() })
  const settledLines = useMemo(() => {
    if (!isReading) return turnLines
    const drawn = drawnRef.current
    const settled = turnLines.filter(
      ({ key, hidden }) =>
        drawn.lines.has(key) ||
        ![...hidden].some((id) => drawn.messages.has(id)),
    )
    return settled.length === turnLines.length ? turnLines : settled
  }, [turnLines, isReading])
  useLayoutEffect(() => {
    drawnRef.current = {
      lines: new Set(settledLines.map(({ key }) => key)),
      messages: new Set(leveled ? allMessages.map(({ id }) => id) : []),
    }
  }, [settledLines, allMessages, leveled])
  const registrations = useKept(
    useMemo(
      () => resolveRegistrations(allMessages, observersById),
      [allMessages, observersById],
    ),
  )
  // Rows somebody clicked in or opened, by key. Answering an approval is not
  // reading.
  const usedRowsRef = useRef(new Set<string>())
  const isInUse = useCallback((rowKeys: readonly string[]) => {
    if (tailStateRef.current === 'paused') return true
    const focused = topLevelRowKey(document.activeElement)
    if (rowKeys.some((key) => key === focused || usedRowsRef.current.has(key)))
      return true
    // Text marked in these rows. What is marked in an older answer stays.
    const selection = document.getSelection()
    if (!selection || selection.isCollapsed) return false
    const marked = selection.getRangeAt(0)
    const keys = new Set(rowKeys)
    return Array.from(contentRef.current?.children ?? []).some(
      (row) =>
        keys.has((row as HTMLElement).dataset.messageRow ?? '') &&
        marked.intersectsNode(row),
    )
  }, [])
  // Short replies to background events that a newer one replaced, where the
  // setting says so. A failed call keeps one in sight, and so does one whose result
  // isn't there yet.
  const foldsUpdates = useFoldUpdates() && foldsTurns
  const [updateFolds] = useState(createUpdateFolds)
  const shownRowKeysRef = useRef<ReadonlySet<string>>(new Set())
  const isRowInUse = useCallback(
    (key: string) =>
      shownRowKeysRef.current.has(key) &&
      (tailState === 'paused' || isInUse([key])),
    [tailState, isInUse],
  )
  const keepsUpdate = useCallback(
    (call: FunctionCallMessage) =>
      keepsInSight(call) ||
      factsOf(call).failed ||
      needsResult(call, renderers),
    [keepsInSight, factsOf, renderers],
  )
  const updates = useMemo(
    () =>
      foldsUpdates
        ? updateFolds(allRows, {
            messages: allMessages,
            idle,
            keepsInSight: keepsUpdate,
            registrations,
            isInUse: isRowInUse,
          })
        : NO_FOLDS,
    [
      foldsUpdates,
      updateFolds,
      allRows,
      allMessages,
      idle,
      keepsUpdate,
      registrations,
      isRowInUse,
    ],
  )
  // The level leaves to a line what stands behind it.
  const allLines = useMemo(
    () => (updates.length > 0 ? [...updates, ...settledLines] : settledLines),
    [updates, settledLines],
  )
  // What the chosen detail level leaves of them, which is all the rest draws.
  const loadCalls = useCallback(
    (calls: readonly FunctionCallMessage[]) =>
      onLoadActivityEntries?.(unloadedEntryIds(calls)),
    [onLoadActivityEntries],
  )
  const {
    messages,
    steps,
    folds,
    hiddenIds,
    reduced,
    activity,
    toggleSteps,
    setTurnOpen,
  } = useDetailLevel({
    messages: allMessages,
    phase: turnVisualPhase,
    awaitingQuestionIds,
    factsOf,
    liveBackgroundCalls,
    folds: allLines,
    readsResults: foldsUpdates,
    focusMessageId,
    loadCalls,
  })
  const isThinking = betweenSteps || activity !== null
  const rows = useMemo(
    () => (messages === allMessages ? allTimeline : timelineRows(messages)),
    [messages, allMessages, allTimeline],
  )
  const unfoldedRows = useMemo(
    () =>
      rows === allTimeline
        ? allRows
        : withWholeBatchKeys(
            flattenTimelineRows(rows, knownRowKeysRef.current),
            allRows,
          ),
    [rows, allTimeline, allRows],
  )
  useLayoutEffect(() => {
    knownRowKeysRef.current = new Set(
      [...allRows, ...unfoldedRows].map(({ key }) => key),
    )
  }, [allRows, unfoldedRows])
  // Read from the raw transcript: a checklist notice is a system row, which
  // this attribution takes for a turn boundary, and the calls after it would
  // leave the reply they follow.
  const fcallsByAssistant = useMemo(
    () => functionCallsByAssistant(rawMessages),
    [rawMessages],
  )
  // A reply names its agent and model only where they change, the first one
  // where the composer doesn't say them. A picked model counts once the chat
  // goes on with it: trying models in the picker moves nothing here.
  let newest = allMessages.length - 1
  while (newest >= 0 && !isTurnText(allMessages[newest])) newest--
  const sentKey = `${sessionId}|${allMessages[newest]?.id}`
  const pickedModel = composer?.model ?? null
  const [sent, setSent] = useState({ key: sentKey, model: pickedModel })
  if (sent.key !== sentKey || (sent.model === null && pickedModel !== null)) {
    setSent({ key: sentKey, model: pickedModel })
  }
  const replyHarness = useContext(ReplyHarnessContext)
  const firstReply = messages.find((m) => m.role === 'assistant')
  const nameFirst =
    firstReply !== undefined &&
    !(
      composer &&
      composerNames(
        { agent: composer.agent, model: sent.model },
        firstReply,
        replyHarness,
      )
    )
  const endedTurnsRef = useRef(new Set<string>())
  const times = useMemo(
    () =>
      turnTimes(allMessages, {
        idle,
        partial: history?.hasMore,
        ended: endedTurnsRef.current,
      }),
    [allMessages, idle, history?.hasMore],
  )
  useLayoutEffect(() => {
    if (idle && times.lastTurn) endedTurnsRef.current.add(times.lastTurn)
  }, [idle, times.lastTurn])
  const presentationKeys = rows.flatMap((row) => {
    if (row.kind === 'activity-group') {
      return [
        ...row.items.map(timelineActivityPresentationKey),
        ...(row.summary ? [row.summary.id] : []),
      ]
    }
    return [row.message.id]
  })
  // One identity ledger spans top-level prose, grouped summaries, calls, and
  // observer activities. Reclassification never makes an existing surface look
  // newly inserted.
  const livePresentationKeys = useLiveEntryKeys(
    presentationKeys,
    transcriptHydrated,
  )
  const [waitingMounted, setWaitingMounted] = useState(Boolean(isThinking))
  if (isThinking && !waitingMounted) setWaitingMounted(true)
  const newestPendingApprovalId = useMemo(() => {
    for (let index = messages.length - 1; index >= 0; index--) {
      const message = messages[index]
      if (
        message.role === 'function-call' &&
        message.pendingApproval === true
      ) {
        return message.id
      }
    }
    return null
  }, [messages])
  const hasPendingApproval = newestPendingApprovalId !== null
  // Same registry `FunctionCallCard` uses for its own raw pane: an
  // assistant-turn copy serializes each call's arguments the same way the
  // call's own card does, so a worker's `redactRaw` (e.g.
  // sandbox-code-runner's runtime_id) has to cover this exit too — see
  // function-call-copy.ts.
  const redactFor = useCallback(
    (functionId: string) => rawRedactor(renderers, functionId),
    [renderers],
  )
  const blockRenderers = useExtMessageBlockRenderers()
  const sideQuotes = useContext(SideChatQuotesContext)

  // Read optionally so isolated renders (Storybook) still work without the
  // ConversationsProvider; the empty state falls back to `ready` there.
  const ctx = useConversationsCtxOptional()

  /* Windowing. Only the rows around the viewport are mounted, in normal flow,
 with a spacer standing in for each run of the others, so tail following
 and prepend restoration keep reading real DOM geometry. A row that leaves
 the window loses its local state, so a row the reader has clicked or
 focused stays mounted for good: that keeps every card's own state,
 including worker UI the host cannot lift, without the card knowing. Live
 rows, a landing target and the selected rows stay while they last. No
 ResizeObserver means no layout to window against (SSR, jsdom), so every
 row renders. */
  const windowed = typeof ResizeObserver !== 'undefined'
  const {
    rows: flatRows,
    hidden: foldedEntries,
    setOpen: setFoldOpen,
    lineComes,
  } = useFolds(unfoldedRows, folds, {
    isInUse,
    focusMessageId,
    // Under a level most of a turn's rows were never there: none may come back
    // for the moment it takes them to go.
    still: reducedMotion || reduced,
  })
  // The same list on every word of a reply: a new one makes the virtualizer
  // work out every row's place again.
  const rowKeys = useKept(
    useMemo(() => flatRows.map((flat) => flat.key), [flatRows]),
  )
  useLayoutEffect(() => {
    shownRowKeysRef.current = new Set(rowKeys)
  }, [rowKeys])
  // A turn names its agent and model once, on its first reply that is there.
  const headerIds = useMemo(
    () =>
      assistantHeaderIds(
        foldedEntries.size > 0
          ? messages.filter((m) => !foldedEntries.has(m.id))
          : messages,
        agentName,
        nameFirst,
      ),
    [messages, foldedEntries, agentName, nameFirst],
  )
  const rowIndexById = useMemo(() => rowIndexByEntryId(flatRows), [flatRows])
  // A thought folded into an earlier one has no row of its own, and neither has
  // a failure that joined the one before: a jump lands on the row of the first.
  const foldKeyById = useMemo(() => {
    const keys = new Map<string, string>()
    for (const flat of flatRows) {
      if (flat.kind !== 'message') continue
      for (const id of rowEntryIds(flat).slice(1)) keys.set(id, flat.key)
    }
    return keys
  }, [flatRows])
  const awaitingQuestionSet = useMemo(
    () => new Set(awaitingQuestionIds),
    [awaitingQuestionIds],
  )
  // Placeholders a display renderer keeps visible in a folded batch (a
  // sub-agent card) are fetched when their page arrives, not when their row
  // mounts: a windowed row mounts as it scrolls in, and a card landing then
  // pushes the transcript down under the reader. So is a result that came as a
  // brief before a renderer was here that can't do with one. Once per id; the store
  // dedupes reads still in flight, and opening a card is the retry.
  const requestedDisplayIdsRef = useRef(new Set<string>())
  const fromBrief = useMemo(
    () => new Set(briefFunctions(renderers)),
    [renderers],
  )
  useKeptAppPictures(rawMessages)
  useEffect(() => {
    if (!onLoadActivityEntries) return
    // The folded ones too: only once it is read can a call show its card.
    const calls = unfoldedRows.flatMap((flat) =>
      flat.kind === 'activity-group'
        ? flat.row.items.flatMap((item) =>
            item.kind === 'function-call' &&
            item.message.unloaded &&
            (isDisplay(item.message.functionId) ||
              bringsAnApp(item.message) ||
              (item.message.brief && !fromBrief.has(item.message.functionId)))
              ? [item.message]
              : [],
          )
        : [],
    )
    const ids = unloadedEntryIds(calls).filter(
      (id) => !requestedDisplayIdsRef.current.has(id),
    )
    if (ids.length === 0) return
    for (const id of ids) requestedDisplayIdsRef.current.add(id)
    void onLoadActivityEntries(ids)
  }, [unfoldedRows, isDisplay, fromBrief, onLoadActivityEntries, bringsAnApp])
  const [stickyRowKeys, setStickyRowKeys] = useState<ReadonlySet<string>>(
    () => new Set(),
  )
  const pinRow = useCallback((key: string | undefined) => {
    if (!key) return
    setStickyRowKeys((current) =>
      current.has(key) ? current : new Set(current).add(key),
    )
  }, [])
  const pinInteractedRow = useCallback(
    (event: SyntheticEvent<HTMLElement>) => {
      const target = event.target as HTMLElement
      // The focus on a row itself is a step by key: `steppedRow` holds it.
      if (event.type === 'focus' && target.dataset.messageRow) return
      pinRow(topLevelRowKey(target))
    },
    [pinRow],
  )
  const [steppedRow, setSteppedRow] = useState<string>()
  const selectedRows = useSelectedRowKeys(contentRef)
  const printing = usePrintChat(containerRef, flatRows.length > 0)
  const copying = useCopyChat(containerRef, contentRef, flatRows.length > 0)
  const remembered = useRememberedRow(
    sessionId,
    Boolean(focusMessageId) ||
      hasPendingApproval ||
      awaitingQuestionIds.length > 0,
    flatRows,
    rowIndexById,
  )
  const rememberedIndex = remembered.target?.index
  const pinnedRowIndexes = useMemo(() => {
    // Paper and the clipboard have no view to draw around.
    if (printing || copying) return new Set(flatRows.keys())
    const pinned = new Set<number>()
    flatRows.forEach((flat, index) => {
      if (isLiveRow(flat)) pinned.add(index)
    })
    for (const key of [...stickyRowKeys, steppedRow ?? '']) {
      const index = rowIndexById.get(key)
      if (index !== undefined) pinned.add(index)
    }
    // Pinned in the commit the request arrives, so the landing effect below
    // finds its row in the DOM and a collapsed batch reveals it in that render.
    const focusIndex = focusMessageId
      ? rowIndexById.get(focusMessageId)
      : undefined
    if (focusIndex !== undefined) pinned.add(focusIndex)
    if (rememberedIndex !== undefined) pinned.add(rememberedIndex)
    // A waiting question card stays mounted: it keeps what the person has
    // ticked so far, and the jump pill can measure where it is.
    for (const id of awaitingQuestionIds) {
      const index = rowIndexById.get(id)
      if (index !== undefined) pinned.add(index)
    }
    if (selectedRows) {
      const anchor = rowIndexById.get(selectedRows.anchor)
      const focus = rowIndexById.get(selectedRows.focus)
      if (anchor !== undefined && focus !== undefined) {
        const last = Math.max(anchor, focus)
        for (let index = Math.min(anchor, focus); index <= last; index++) {
          pinned.add(index)
        }
      }
    }
    return pinned
  }, [
    printing,
    copying,
    flatRows,
    focusMessageId,
    rowIndexById,
    selectedRows,
    steppedRow,
    stickyRowKeys,
    awaitingQuestionIds,
    rememberedIndex,
  ])
  const prevFirstIdRef = useRef<string | undefined>(undefined)
  const renderedRowKeysRef = useRef<readonly string[]>([])
  // Only rows already mounted: one first mounted in this commit would add its
  // real height to the delta the prepend restoration reads, and then be
  // corrected a second time when it is measured. A short chat mounts everything
  // anyway, so it only needs this for a paused reader, the one who gets that
  // correction.
  const frozenRowIndexes =
    isHistoryPrepend(prevFirstIdRef.current, rawMessages) &&
    (tailStateRef.current === 'paused' || flatRows.length > WINDOW_MIN_ROWS)
      ? flatRows.flatMap((flat, index) =>
          renderedRowKeysRef.current.includes(flat.key) ? [index] : [],
        )
      : null
  // Guessed anew once the first rows were drawn, still behind the veil: a new
  // key function makes the virtualizer ask for every height again.
  const [rowHeights] = useState(createRowHeights)
  const landed = tailState !== 'initializing'
  // biome-ignore lint/correctness/useExhaustiveDependencies: `landed` asks for the heights again, see above.
  const getRowKey = useCallback(
    (index: number) => rowKeys[index] ?? index,
    [rowKeys, landed],
  )
  const virtualizer = useVirtualizer<HTMLElement, HTMLDivElement>({
    enabled: windowed,
    count: flatRows.length,
    getScrollElement: () => containerRef.current,
    getItemKey: getRowKey,
    estimateSize: (index) => rowHeights.guess(flatRows[index]),
    overscan: WINDOW_OVERSCAN_ROWS,
    initialRect: { width: 0, height: windowed ? window.innerHeight : 0 },
    observeElementRect: observeNonEmptyRect,
    measureElement: (element, entry, instance) => {
      const slot = measureRowSlot(element, entry, instance)
      const flat = flatRows[instance.indexFromElement(element)]
      if (flat) rowHeights.learn(flat, slot, element.offsetWidth)
      return slot
    },
    // Recorded so a correction is not read as the reader scrolling up.
    scrollToFn: (offset, { adjustments = 0 }) => {
      const container = containerRef.current
      if (!container) return
      glideTargetRef.current = null
      container.scrollTop = offset + adjustments
      lastScrollTopRef.current = container.scrollTop
    },
    rangeExtractor: (range) =>
      windowedRowIndexes(range, {
        opening: tailState === 'initializing',
        frozen: frozenRowIndexes,
        pinned: pinnedRowIndexes,
      }),
  })
  const landingRef = useRef<RowLanding | null>(null)
  const correctedRef = useRef(false)
  /** The list has just been put in its place with the drawn rows as they are
   *  now. Without this, one that changed right before would be reported after
   *  it, and corrected for a second time. */
  const takeHeights = useCallback(() => {
    correctedRef.current = true
    for (const node of virtualizer.elementsCache.values()) {
      // None in a pane that isn't shown: what is known of the row stays.
      const { height } = node.getBoundingClientRect()
      if (!node.isConnected || height === 0) continue
      virtualizer.resizeItem(
        virtualizer.indexFromElement(node),
        rowSlot(node, height),
      )
    }
    correctedRef.current = false
  }, [virtualizer])
  const drawnHeldRef = useRef(0)
  // Keep what a paused reader sees still when a row above them changes height.
  // While following, the tail loop owns the offset. Live rects, because
  // `item.start` is stale until the next render while each correction in this
  // pass has already moved the offset. A row straddling the top edge only counts
  // on its first measurement: once known, its growth happens below the part in
  // view.
  virtualizer.shouldAdjustScrollPositionOnItemSizeChange = (
    item,
    delta,
    instance,
  ) => {
    if (tailStateRef.current !== 'paused' || landingRef.current) return false
    if (correctedRef.current) return false
    const rect = instance.elementsCache.get(item.key)?.getBoundingClientRect()
    const top = instance.scrollElement?.getBoundingClientRect().top
    if (!rect || top === undefined) return false
    // Held back in this pass, for a row above: it isn't drawn yet, so this row
    // stands that much too low.
    const undrawn = heldOffset(instance) - drawnHeldRef.current
    const above = instance.itemSizeCache.has(item.key)
      ? rect.bottom - undrawn - delta <= top
      : rect.top - undrawn < top
    return above && !readingPlace.takes(delta)
  }
  const virtualItems = windowed ? virtualizer.getVirtualItems() : null
  const held = windowed ? heldOffset(virtualizer) : 0
  useLayoutEffect(() => {
    drawnHeldRef.current = held
  })
  useLayoutEffect(() => {
    renderedRowKeysRef.current =
      virtualItems?.map((item) => String(item.key)) ?? []
  })
  /* A height floor under the window. When the window moves (the open, a
 jump to the latest message, rows streaming in) React removes every row
 that leaves before it inserts the ones that arrive, so for a moment the
 stack holds little more than the spacers that are going. WebKit (every
 browser on an iPhone) clamps the offset to that short stack and never
 gives it back: the list landed at the top on open and snapped away from
 the latest message right after a jump, and only in a chat long enough to
 window, so the longer the chat the more it broke. The stack keeps a
 min-height of its height at the last commit, so nothing in a commit can
 shrink it; after the commit the floor drops to the rows' real extent,
 measured from the children so the floor itself never counts, and it
 follows any child that resizes between commits. */
  const floorObserverRef = useRef<ResizeObserver | null>(null)
  const applyHeightFloor = useCallback(() => {
    const content = contentRef.current
    if (!content) return
    const top = content.getBoundingClientRect().top
    let bottom = top
    for (const child of content.children) {
      const rect = child.getBoundingClientRect()
      if (rect.height > 0 && rect.bottom > bottom) bottom = rect.bottom
    }
    const extent = Math.ceil(bottom - top)
    content.style.minHeight = extent > 0 ? `${extent}px` : ''
  }, [])
  useLayoutEffect(() => {
    const content = contentRef.current
    if (!windowed || !content) return
    applyHeightFloor()
    if (typeof ResizeObserver === 'undefined') return
    floorObserverRef.current ??= new ResizeObserver(applyHeightFloor)
    const observer = floorObserverRef.current
    observer.disconnect()
    for (const child of content.children) observer.observe(child)
  })
  useEffect(
    () => () => {
      floorObserverRef.current?.disconnect()
      floorObserverRef.current = null
    },
    [],
  )
  // A hidden tab runs no ResizeObserver: a row growing there would leave the
  // window with the height it had when it mounted.
  useLayoutEffect(() => {
    if (!windowed || !document.hidden) return
    for (const node of virtualizer.elementsCache.values()) {
      if (!node.isConnected) continue
      virtualizer.resizeItem(
        virtualizer.indexFromElement(node),
        rowSlot(node, node.offsetHeight),
      )
    }
  })
  // What the reader chose for a batch or a folded message, kept here to outlive its time in the
  // window. Nothing else is remembered: a batch left alone shows what a reload
  // would show.
  const expandedGroupsRef = useRef(new Map<string, boolean>())
  // What the reader opened and closed, kept to outlive a row's time in the
  // window and the time another chat is looked at.
  const keptOpen = useMemo(() => keptOpenIn(sessionId), [sessionId])
  /** Whether the reader is in this element, so it must not change under them. */
  const readerIsIn = useCallback((element: HTMLElement | null) => {
    const container = containerRef.current
    if (!element || !container) return false
    if (element.contains(document.activeElement)) return true
    const selection = document.getSelection()
    if (selection && !selection.isCollapsed) {
      if (selection.getRangeAt(0).intersectsNode(element)) return true
    }
    if (tailStateRef.current !== 'paused') return false
    const box = container.getBoundingClientRect()
    const rect = element.getBoundingClientRect()
    return rect.bottom > box.top && rect.top < box.bottom
  }, [])

  const tailReturn = useTailReturn(containerRef, flatRows.length > 0)
  const transitionTailState = useCallback(
    (next: TailScrollState) => {
      if (tailStateRef.current === next) return
      tailStateRef.current = next
      tailReturn.current.left = false
      setTailState(next)
    },
    [tailReturn],
  )

  const cancelTailAnimation = useCallback(() => {
    if (animationFrameRef.current !== null) {
      cancelAnimationFrame(animationFrameRef.current)
      animationFrameRef.current = null
    }
    lastAnimationTimeRef.current = null
    lastGlideWriteRef.current = null
  }, [])

  /** Whether the write moved the window, so a commit with new rows is coming. */
  const writeScrollTop = useCallback(
    (container: HTMLElement, scrollTop: number, drawNow = false) => {
      glideTargetRef.current = null
      container.scrollTop = scrollTop
      // Programmatic scroll events arrive later. Recording the clamped value
      // now keeps them from looking like manual upward movement.
      lastScrollTopRef.current = container.scrollTop
      // The virtualizer would only hear of this from that later event, and
      // until then a row resize would write back from the stale offset. Told
      // now, it reads that event as a no-op, so the window moves from here.
      const before = virtualizer.range
      virtualizer.scrollOffset = container.scrollTop + heldOffset(virtualizer)
      const after = virtualizer.calculateRange()
      const moved =
        after?.startIndex !== before?.startIndex ||
        after?.endIndex !== before?.endIndex
      if (moved) virtualizer.options.onChange?.(virtualizer, drawNow)
      return moved
    },
    [virtualizer],
  )

  /**
   * Center a mounted row. A far or upward landing jumps: the smooth path would
   * cross rows mounting above it, each one correcting the offset and cancelling
   * the glide. `settling` only places the row: a jump alone starts a hold.
   */
  const glideTo = useCallback(
    (container: HTMLElement, top: number) => {
      tailReturn.current.person = false
      glideTargetRef.current = top
      container.scrollTo({ top, behavior: 'smooth' })
    },
    [tailReturn],
  )
  const centerLandingRef = useRef<{
    node: HTMLElement
    until: number
    /** An older page is on its way: it lands above the row. */
    pageComes: boolean
  } | null>(null)
  const scrollRowToCenter = useCallback(
    (container: HTMLElement, node: HTMLElement, settling = false) => {
      const target = Math.min(
        tailScrollTarget(container),
        centeredTop(container, node),
      )
      const jump =
        settling ||
        reducedMotionRef.current ||
        target < container.scrollTop ||
        target - container.scrollTop > container.clientHeight * 2
      if (!jump) {
        centerLandingRef.current = null
        glideTo(container, target)
        return
      }
      const from = container.scrollTop
      writeScrollTop(container, target)
      const until = performance.now() + JUMP_LANDING_MS
      const landing = centerLandingRef.current
      if (!settling) {
        centerLandingRef.current = { node, until, pageComes: false }
      } else if (landing?.node !== node) {
        // Another row is being placed: two would pull at the list.
        centerLandingRef.current = null
      } else if (Math.abs(container.scrollTop - from) >= 1) {
        landing.until = until
      }
    },
    [glideTo, writeScrollTop],
  )
  /** A call that is gone to in a batch that opens for it: the list grows under
   *  the view, and takes the call along. */
  const arrivingRef = useRef<{ row: HTMLElement; until: number } | null>(null)

  /**
   * One retargetable animation follows the live tail. ResizeObserver callbacks
   * only ask for this loop; they never create competing smooth-scroll jobs.
   */
  const scheduleTailFollow = useCallback(() => {
    const container = containerRef.current
    if (!container || tailStateRef.current !== 'following') return

    const target = tailScrollTarget(container)
    if (
      reducedMotionRef.current ||
      glideOverriddenRef.current ||
      performance.now() < landingUntilRef.current
    ) {
      cancelTailAnimation()
      writeScrollTop(container, target)
      return
    }
    if (animationFrameRef.current !== null) return

    const step = (time: number) => {
      animationFrameRef.current = null
      const currentContainer = containerRef.current
      if (!currentContainer || tailStateRef.current !== 'following') {
        lastAnimationTimeRef.current = null
        return
      }

      const nextTarget = tailScrollTarget(currentContainer)
      const current = currentContainer.scrollTop
      // The browser put the last step back (WebKit's threaded scrolling):
      // gliding on would restart from there every few frames and judder short
      // of the tail forever. One direct write lands, and this list follows by
      // direct writes from now on.
      if (
        wasTailGlideOverridden(lastGlideWriteRef.current, {
          scrollTop: current,
          scrollHeight: currentContainer.scrollHeight,
          clientHeight: currentContainer.clientHeight,
        })
      ) {
        glideOverriddenRef.current = true
        lastGlideWriteRef.current = null
        writeScrollTop(currentContainer, nextTarget, true)
        lastAnimationTimeRef.current = null
        return
      }
      const remaining = nextTarget - current
      if (Math.abs(remaining) <= TAIL_GLIDE_SETTLE_DISTANCE_PX) {
        writeScrollTop(currentContainer, nextTarget)
        lastAnimationTimeRef.current = null
        return
      }

      const previousTime = lastAnimationTimeRef.current
      const elapsed = previousTime === null ? 1000 / 60 : time - previousTime
      lastAnimationTimeRef.current = time
      // Many rows at once make a step longer than the spare rows reach. Drawn a
      // moment later, the rows there would miss this frame and it would be empty.
      writeScrollTop(
        currentContainer,
        nextTailScrollTop(current, nextTarget, elapsed),
        true,
      )
      // Drawing runs the list's effects, and one of them can stop the glide.
      if (tailStateRef.current !== 'following') {
        lastAnimationTimeRef.current = null
        return
      }
      // The browser rounds the offset, so a step under a pixel lands nowhere:
      // the glide would spin short of the tail, every frame, until new content.
      if (currentContainer.scrollTop === current) {
        writeScrollTop(currentContainer, nextTarget)
        lastAnimationTimeRef.current = null
        return
      }
      lastGlideWriteRef.current = {
        scrollTop: currentContainer.scrollTop,
        scrollHeight: currentContainer.scrollHeight,
        clientHeight: currentContainer.clientHeight,
      }
      animationFrameRef.current = requestAnimationFrame(step)
    }

    lastGlideWriteRef.current = null
    animationFrameRef.current = requestAnimationFrame(step)
  }, [cancelTailAnimation, writeScrollTop])

  // The landed row carries `data-flash="true"` for as long as it flashes:
  // a mark the reduced-motion case, tests and reviewers can see.
  const flashRef = useRef<{ node: HTMLElement; timer: number } | null>(null)
  const endFlash = useCallback(() => {
    const flash = flashRef.current
    if (!flash) return
    flashRef.current = null
    window.clearTimeout(flash.timer)
    delete flash.node.dataset.flash
  }, [])
  useEffect(() => endFlash, [endFlash])
  const flashRow = useCallback(
    (node: HTMLElement) => {
      endFlash()
      node.dataset.flash = 'true'
      flashRef.current = {
        node,
        timer: window.setTimeout(endFlash, JUMP_FLASH_MS),
      }
      if (typeof node.animate !== 'function') return
      node.animate(
        [
          {
            backgroundColor: 'color-mix(in srgb, currentColor 5%, transparent)',
          },
          { backgroundColor: 'transparent' },
        ],
        // 1.2 s: the landing of a jump (chat-projects §1.3.6).
        { duration: JUMP_FLASH_MS, easing: 'ease-out' },
      )
    },
    [endFlash],
  )
  /* Opening veil. From mount until the first page has landed AND its layout
 has gone quiet, the list is laid out and scrolled to the tail behind a
     `visibility: hidden` veil with a loading line in front. The loaded state
 a reader first sees must be final: no rows popping in, no glide chasing
 late layout (images, rich cards, fonts, lazy chips). Quiet means no
 content resize for OPEN_SETTLE_QUIET_MS; OPEN_SETTLE_MAX_MS caps the
 wait so a page that keeps growing (a live turn, slow images) still
 reveals. ChatView is keyed by conversation id, so every open starts
 veiled, including a cached transcript re-opened. */
  const [opening, setOpening] = useState(true)
  const openingRef = useRef(true)
  const [openingIndicator, setOpeningIndicator] = useState(false)
  const readingPlace = useReadingPlace({
    remembered,
    containerRef,
    contentRef,
    tailStateRef,
    openingRef,
    moveTo: writeScrollTop,
  })
  const {
    start: openAtPlace,
    startAt: openAt,
    release: releasePlace,
    jumps: leavePlace,
    giveUp: giveUpPlace,
  } = readingPlace
  const openQuietTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const transcriptHydratedRef = useRef(transcriptHydrated)
  transcriptHydratedRef.current = transcriptHydrated
  const finishOpening = useCallback(() => {
    if (!openingRef.current) return
    // A pane that isn't shown has no layout to land in. It opens once it is:
    // that changes its size, and the quiet timer starts again.
    if (!isShown(containerRef.current)) return
    openingRef.current = false
    if (openQuietTimerRef.current !== null) {
      clearTimeout(openQuietTimerRef.current)
      openQuietTimerRef.current = null
    }
    // Off before the last landing, not with the next draw: a picture that comes
    // in between would still take its size as if nobody read yet.
    containerRef.current?.removeAttribute('data-transcript-opening')
    releasePlace()
    takeHeights()
    setOpening(false)
    // Landed behind the veil: the flash starts where it can be seen.
    if (flashRef.current) flashRow(flashRef.current.node)
  }, [flashRow, releasePlace, takeHeights])
  /* Every layout change while opening re-arms the quiet timer; the open ends
 when it fires. Before hydration there is nothing to settle yet. */
  const noteOpeningLayout = useCallback(() => {
    if (!openingRef.current || !transcriptHydratedRef.current) return
    if (openQuietTimerRef.current !== null) {
      clearTimeout(openQuietTimerRef.current)
    }
    openQuietTimerRef.current = setTimeout(finishOpening, OPEN_SETTLE_QUIET_MS)
  }, [finishOpening])
  useEffect(() => {
    if (!transcriptHydrated || !opening) return
    noteOpeningLayout()
    // Counts only while the pane is shown: one shown just before the end of
    // this time still has to draw and measure its rows.
    let shown = isShown(containerRef.current)
    const cap = setInterval(() => {
      const before = shown
      shown = isShown(containerRef.current)
      if (before) finishOpening()
    }, OPEN_SETTLE_MAX_MS)
    return () => clearInterval(cap)
  }, [transcriptHydrated, opening, noteOpeningLayout, finishOpening])
  // The card the last notice jump landed on: the next jump goes on from
  // there. Forgotten once that card no longer waits.
  const [landedQuestionId, setLandedQuestionId] = useState<string | null>(null)
  const lastLandedQuestion =
    landedQuestionId && awaitingQuestionIds.includes(landedQuestionId)
      ? landedQuestionId
      : null
  const { offscreen: offscreenQuestions, check: checkQuestions } =
    useOffscreenQuestions(
      awaitingQuestionIds,
      containerRef,
      contentRef,
      !opening,
      lastLandedQuestion,
    )
  useEffect(() => {
    if (!opening) return
    const timer = setTimeout(
      () => setOpeningIndicator(true),
      OPEN_INDICATOR_DELAY_MS,
    )
    return () => clearTimeout(timer)
  }, [opening])
  useEffect(
    () => () => {
      if (openQuietTimerRef.current !== null) {
        clearTimeout(openQuietTimerRef.current)
      }
    },
    [],
  )

  const hasScrollableContent =
    messages.length > 0 ||
    Boolean(header) ||
    Boolean(setupCard) ||
    waitingMounted ||
    Boolean(queue)

  /* Opening a session lands on the latest exchange before paint. ChatView is
 keyed by conversation id, so every open gets a fresh initializing state;
 the first hydrated content is always an instant jump, never a glide. */
  // biome-ignore lint/correctness/useExhaustiveDependencies: message identity and thinking are deliberate pre-paint layout triggers while a transcript hydrates.
  useLayoutEffect(() => {
    if (didInitialScrollRef.current || !hasScrollableContent) return
    if (tailStateRef.current === 'paused') return
    const container = containerRef.current
    if (!container) return
    cancelTailAnimation()
    writeScrollTop(container, tailScrollTarget(container))
    if (!transcriptHydrated) return
    didInitialScrollRef.current = true
    rowHeights.forget()
    transitionTailState(openAtPlace() ? 'paused' : 'following')
  }, [
    cancelTailAnimation,
    hasScrollableContent,
    isThinking,
    messages,
    openAtPlace,
    rowHeights,
    transcriptHydrated,
    transitionTailState,
    writeScrollTop,
  ])

  /* Content height can change without a messages identity change: markdown
 wraps, images load, results expand, the waiting indicator mounts, or the pane
 resizes. Observe both the content and viewport, coalescing all of it into
 the single follow loop. A paused reader is never moved. */
  useEffect(() => {
    if (!hasScrollableContent || typeof ResizeObserver === 'undefined') return
    const container = containerRef.current
    const content = contentRef.current
    if (!container || !content) return

    let previousTarget = tailScrollTarget(container)
    const observer = new ResizeObserver(() => {
      const target = tailScrollTarget(container)
      const growth = Math.max(0, target - previousTarget)
      previousTarget = target
      noteOpeningLayout()
      const arriving = arrivingRef.current
      if (arriving && performance.now() < arriving.until) {
        revealInList(arriving.row)
        scrollRowToCenter(container, arriving.row, true)
        return
      }
      if (tailStateRef.current === 'paused') {
        // All in view once the keyboard is gone: no scroll event will say so.
        if (target <= TAIL_REARM_DISTANCE_PX && pullsKeyboardAway()) {
          transitionTailState('following')
        }
        return
      }
      if (!didInitialScrollRef.current || openingRef.current) {
        // Hydration and the veiled settle include late layout (images, rich
        // cards, fonts). Keep the tail pinned with direct writes: nothing
        // glides while nothing is visible, and the reveal shows the settled
        // bottom, never a scroll in progress.
        writeScrollTop(container, target)
        return
      }
      // Moving focus or find-in-page scrolls up with no gesture to pause on, and
      // then rows mounting there change the height. Far from the tail by more
      // than this growth, with no glide of ours running, the reader went there.
      if (
        animationFrameRef.current === null &&
        performance.now() >= landingUntilRef.current &&
        tailDistanceFromBottom(container) - growth > container.clientHeight
      ) {
        transitionTailState('paused')
        return
      }
      // Without a glide this goes to the end at once: the rows there are drawn
      // before the frame is shown.
      flushSync(scheduleTailFollow)
    })
    observer.observe(container)
    observer.observe(content)
    return () => observer.disconnect()
  }, [
    hasScrollableContent,
    noteOpeningLayout,
    pullsKeyboardAway,
    scheduleTailFollow,
    scrollRowToCenter,
    transitionTailState,
    writeScrollTop,
  ])

  useEffect(() => {
    if (reducedMotion && tailStateRef.current === 'following') {
      scheduleTailFollow()
    }
  }, [reducedMotion, scheduleTailFollow])

  /* Upward infinite scroll. The sentinel sits above the first message; while
 older history exists and none is loading, its entering the (margin-
 extended) viewport asks for the page above. Armed ONLY for a reader who
 has scrolled away from the tail (`paused`): opening a session lands at
 the bottom in `following`, and a short first page has the sentinel in
 view right there, so arming in that state pulled in page after page the
 reader never asked for. A page that is too short to scroll cannot be
 scrolled up either; the edge row offers the load as a button instead.
 Observed once per arming: the effect re-arms when `loadingOlder` clears,
 so a reader still heading up keeps getting pages ahead of them. A failed
 page does NOT re-arm (the row offers the retry) or a dead connection
 would loop request after request. */
  const hasOlderHistory = history?.hasMore === true
  const loadingOlder = history?.loadingOlder === true
  const olderHistoryError = history?.error
  const holdsOlder = foldedEntries.size > 0 || hiddenIds.size > 0
  const {
    held: olderHeld,
    hold: holdOlder,
    movedUp: movedUpForOlder,
    touched: touchedForOlder,
  } = useOlderHold()
  const onLoadOlderRef = useRef(onLoadOlder)
  onLoadOlderRef.current = onLoadOlder
  const looksForQuestion = useQuestionAbove({
    // Of a turn. Above earlier updates there are only more of them.
    line:
      hasOlderHistory &&
      flatRows[0]?.kind === 'fold' &&
      flatRows[0].key.startsWith('turn:')
        ? flatRows[0].key
        : null,
    opened: transcriptHydrated && flatRows.length > 0,
    ready:
      transcriptHydrated &&
      !loadingOlder &&
      !olderHistoryError &&
      onLoadOlder !== undefined,
    firstId: rawMessages[0]?.id,
    load: useCallback(() => onLoadOlderRef.current?.(), []),
  })
  useEffect(() => {
    if (
      !hasOlderHistory ||
      loadingOlder ||
      olderHistoryError ||
      olderHeld ||
      looksForQuestion ||
      !onLoadOlder ||
      !transcriptHydrated ||
      tailState !== 'paused' ||
      typeof IntersectionObserver === 'undefined'
    ) {
      return
    }
    const container = containerRef.current
    const sentinel = topSentinelRef.current
    if (!container || !sentinel) return
    let requested = false
    const observer = new IntersectionObserver(
      (entries) => {
        if (requested || !entries.some((entry) => entry.isIntersecting)) return
        requested = true
        onLoadOlderRef.current?.()
      },
      { root: container, rootMargin: OLDER_PAGE_ROOT_MARGIN },
    )
    observer.observe(sentinel)
    return () => observer.disconnect()
  }, [
    hasOlderHistory,
    loadingOlder,
    olderHistoryError,
    olderHeld,
    looksForQuestion,
    onLoadOlder,
    tailState,
    transcriptHydrated,
  ])

  /* Prepend scroll restoration. A page landing above the fold pushes
 everything down by its height; the reader must not notice. The height
 recorded at the last commit (and refreshed by the resize observer, since
 images and cards grow without a re-render) is what the rows
 measured before this commit; the difference in the rows' height is
 exactly how far the content moved. The BASE is the container's live scrollTop,
 not the recorded one: a paused reader keeps scrolling while the page is
 in flight and no re-render records that, and with scroll anchoring off
 the live value is still where the reader is at this instant. Written
 through `writeScrollTop` so the resulting scroll event is not mistaken
 for a manual gesture. Applied in EVERY tail state, not just `paused`:
 for a reader at the bottom the shifted offset IS the new bottom (the
 browser clamps it there), so the follow loop finds nothing to glide. It
 cannot be left to the follow loop: the observer re-arms in this same
 commit, and with the offset still at its old value the viewport sits on
 the TOP of the page that just landed, sentinel in view, so the next page
 is requested before the glide has moved a pixel, and the whole history
 cascades in on a short first page. `didInitialScrollRef` is left alone,
 this is not the open. */
  const prevMetricsRef = useRef<PrependScrollMetrics | null>(null)
  const heightOf = useCallback(
    // The rows', not the scroller's: that one also grows by the room it keeps
    // for the button to the latest message, and no observer says so.
    (container: HTMLElement) =>
      contentRef.current?.offsetHeight ?? container.scrollHeight,
    [],
  )
  const recordScrollMetrics = useCallback(
    (container: HTMLElement) => {
      prevMetricsRef.current = {
        scrollTop: container.scrollTop,
        scrollHeight: heightOf(container),
      }
    },
    [heightOf],
  )
  useLayoutEffect(() => {
    const container = containerRef.current
    // The raw head: a checklist notice takes its id from the first call it
    // folds, which an older page can replace.
    const firstId = rawMessages[0]?.id
    const prevFirstId = prevFirstIdRef.current
    prevFirstIdRef.current = firstId
    if (!container) return
    const previous = prevMetricsRef.current
    if (previous !== null && isHistoryPrepend(prevFirstId, rawMessages)) {
      writeScrollTop(
        container,
        scrollTopAfterPrepend(
          {
            scrollTop: container.scrollTop,
            scrollHeight: previous.scrollHeight,
          },
          heightOf(container),
        ),
      )
      // Also a row that changed with the page: the first reply hands its
      // agent's name to an older one.
      takeHeights()
      holdOlder(holdsOlder)
    }
    recordScrollMetrics(container)
  }, [
    heightOf,
    rawMessages,
    holdsOlder,
    holdOlder,
    recordScrollMetrics,
    takeHeights,
    writeScrollTop,
  ])
  /** The row in the middle of the view, for somebody who reads further up. The
   *  line a finished turn gets above it must not push it down. */
  const readRowRef = useRef<{ row: Element; top: number } | null>(null)
  useLayoutEffect(() => {
    const container = containerRef.current
    const read = readRowRef.current
    readRowRef.current = null
    if (!container || tailStateRef.current !== 'paused') return
    if (read?.row.isConnected) {
      const moved = read.row.getBoundingClientRect().top - read.top
      if (moved !== 0) writeScrollTop(container, container.scrollTop + moved)
      takeHeights()
    }
    if (!lineComes) return
    const { top, height } = container.getBoundingClientRect()
    const row = Array.from(contentRef.current?.children ?? []).find(
      (child) => child.getBoundingClientRect().bottom > top + height / 2,
    )
    if (row) readRowRef.current = { row, top: row.getBoundingClientRect().top }
  })
  // The rows around a jump mount in the next commits, each with a guess for its
  // height until then, and one in view above the target moves it. So the row is
  // held where it landed until nothing moved it for a moment, or the reader
  // scrolls (`handleScroll`). After the restoration above: a page that lands in
  // the same commit would push the row away once more.
  useLayoutEffect(() => {
    const landing = centerLandingRef.current
    const container = containerRef.current
    if (!landing || !container) return
    if (
      tailStateRef.current !== 'paused' ||
      !landing.node.isConnected ||
      (performance.now() > landing.until && !landing.pageComes)
    ) {
      centerLandingRef.current = null
      return
    }
    scrollRowToCenter(container, landing.node, true)
    // While the list still scrolls, those rows report their height only after
    // this, and each one above would move the target away again.
    takeHeights()
    landing.pageComes = loadingOlder
  })
  useEffect(() => {
    if (typeof ResizeObserver === 'undefined') return
    const container = containerRef.current
    const content = contentRef.current
    if (!container || !content) return
    const observer = new ResizeObserver(() => recordScrollMetrics(container))
    observer.observe(content)
    return () => observer.disconnect()
  }, [recordScrollMetrics])

  useEffect(() => cancelTailAnimation, [cancelTailAnimation])

  const pauseTailFollow = useCallback(() => {
    const container = containerRef.current
    if (
      !container ||
      container.scrollHeight <= container.clientHeight + TAIL_REARM_DISTANCE_PX
    ) {
      return
    }
    cancelTailAnimation()
    transitionTailState('paused')
  }, [cancelTailAnimation, transitionTailState])

  // One function for good: a line's row draws again only when the line changes.
  const toggleFold = useStableCallback((key: string, open: boolean) => {
    // Opening a fold pauses following so the reader keeps their place.
    if (!open) pauseTailFollow()
    setFoldOpen(key, !open)
    // Should the turn go on, its line goes: what was opened stays.
    const fold = folds.find((one) => one.key === key)
    if (reduced && fold) setTurnOpen(fold.members ?? fold.hidden, !open)
  })

  // A worker that shows something further up, as reading aloud does, asks for
  // it (`ade/skills/injectable-ui.md`). Claimed, so that it knows it was heard.
  // With the list itself: an empty chat has none yet.
  const listRef = useCallback(
    (list: HTMLElement | null) => {
      containerRef.current = list
      if (!list) return
      const stop = (event: Event) => {
        event.preventDefault()
        pauseTailFollow()
      }
      list.addEventListener(STOP_FOLLOWING, stop)
      return () => {
        list.removeEventListener(STOP_FOLLOWING, stop)
        containerRef.current = null
      }
    },
    [pauseTailFollow],
  )
  const jumpAway = useCallback(() => {
    centerLandingRef.current = null
    leavePlace()
    pauseTailFollow()
  }, [leavePlace, pauseTailFollow])
  const jumpToRow = useJumpToRow({
    landingRef,
    containerRef,
    virtualizer,
    reducedMotionRef,
    writeScrollTop,
    glideTo,
    pauseTailFollow: jumpAway,
  })

  /** Up, by wheel, finger or key, unless something inside scrolls instead. */
  const pauseByReader = useCallback(
    (target: EventTarget) => {
      const container = containerRef.current
      if (container && scrollsList(container, target, 'up')) {
        movedUpForOlder()
        pauseTailFollow()
      }
    },
    [movedUpForOlder, pauseTailFollow],
  )

  /** Down, at the end already: nothing scrolls, so no scroll event says it. */
  const resumeAtTail = useCallback(
    (target: EventTarget) => {
      const container = containerRef.current
      if (tailStateRef.current !== 'paused' || !container) return
      if (!isAtTail(container) || !scrollsList(container, target, 'down'))
        return
      transitionTailState('following')
      scheduleTailFollow()
    },
    [scheduleTailFollow, transitionTailState],
  )
  /* A row the reader opens grows down from where it is: following the tail
 would push it up, out from under the pointer. With nothing left below, the
 list follows again. */
  const holdPlace = useCallback(() => {
    cancelTailAnimation()
    transitionTailState('paused')
    requestAnimationFrame(() => {
      const container = containerRef.current
      if (
        container &&
        tailDistanceFromBottom(container) <= TAIL_REARM_DISTANCE_PX
      ) {
        transitionTailState('following')
      }
    })
  }, [cancelTailAnimation, transitionTailState])

  const handleScroll = useCallback(
    (event: UIEvent<HTMLElement>) => {
      const container = event.currentTarget
      const currentScrollTop = container.scrollTop
      // Every write of ours is recorded: this one is the reader's.
      if (currentScrollTop !== lastScrollTopRef.current) {
        centerLandingRef.current = null
      }
      // The list's own writes are recorded, so this one is the reader's.
      if (currentScrollTop < lastScrollTopRef.current) movedUpForOlder()
      const returning = isReturning(tailReturn.current, container)
      // A smooth jump is on its way down as well, and may end at the tail.
      // Ours is every scroll that gets nearer to its target, the last pixel too.
      const glide = glideTargetRef.current
      const ours =
        glide !== null &&
        !tailReturn.current.person &&
        !mouseHeldRef.current &&
        Math.abs(currentScrollTop - glide) <=
          Math.abs(lastScrollTopRef.current - glide)
      let nextState = tailStateAfterScroll(
        tailStateRef.current,
        ours ? currentScrollTop : lastScrollTopRef.current,
        container,
        mouseHeldRef.current,
        returning,
      )
      // The keyboard's room brought the end here, not the reader. With all of
      // the chat in view there is no scroll left that could follow again.
      if (tailStateRef.current === 'paused' && pullsKeyboardAway()) {
        nextState =
          tailScrollTarget(container) > TAIL_REARM_DISTANCE_PX
            ? 'paused'
            : 'following'
      }
      if (!ours) glideTargetRef.current = null
      if (nextState === 'paused') cancelTailAnimation()
      const returned =
        tailStateRef.current === 'paused' && nextState === 'following'
      transitionTailState(nextState)
      if (returned) scheduleTailFollow()
      lastScrollTopRef.current = currentScrollTop
      // A prepend restores against the offset the reader was at, not the
      // one at the last commit.
      recordScrollMetrics(container)
      checkQuestions()
    },
    [
      cancelTailAnimation,
      movedUpForOlder,
      recordScrollMetrics,
      scheduleTailFollow,
      tailReturn,
      transitionTailState,
      checkQuestions,
      pullsKeyboardAway,
    ],
  )

  // A picture takes its size: the tail is written, not glided to, so that the
  // text below it doesn't go down and come back.
  const handlePictureLoad = useCallback(() => {
    landingUntilRef.current = Math.max(
      landingUntilRef.current,
      performance.now() + PICTURE_LANDING_MS,
    )
  }, [])

  const onStep = useCallback(
    (delta: 1 | -1) => {
      leavePlace()
      // Going up lets go of the end, as Page Up does.
      if (delta === -1) pauseTailFollow()
    },
    [leavePlace, pauseTailFollow],
  )
  useMessageSteps({
    stepRef,
    containerRef,
    contentRef,
    flatRows,
    mountRow: setSteppedRow,
    onStep,
  })

  const handleWheel = useCallback(
    (event: WheelEvent<HTMLElement>) => {
      arrivingRef.current = null
      if (isSidewaysWheel(event)) return
      if (event.deltaY < 0) pauseByReader(event.target)
      else if (event.deltaY > 0) resumeAtTail(event.target)
    },
    [pauseByReader, resumeAtTail],
  )

  const handleMouseDown = useCallback(() => {
    arrivingRef.current = null
    touchedForOlder()
    mouseHeldRef.current = true
    // A drag ends without a `mouseup`.
    const release = () => {
      mouseHeldRef.current = false
      window.removeEventListener('mouseup', release)
      window.removeEventListener('dragend', release)
    }
    window.addEventListener('mouseup', release)
    window.addEventListener('dragend', release)
  }, [touchedForOlder])

  const handleTouchStart = useCallback(
    (event: TouchEvent<HTMLElement>) => {
      arrivingRef.current = null
      touchedForOlder()
      lastTouchRef.current = touchPoint(event)
    },
    [touchedForOlder],
  )

  const handleTouchMove = useCallback(
    (event: TouchEvent<HTMLElement>) => {
      const next = touchPoint(event)
      const previous = lastTouchRef.current
      if (next && previous) {
        // More down than sideways: a swipe over a table wobbles.
        const down = next.y - previous.y
        const sideways = Math.abs(next.x - previous.x)
        if (down > sideways) pauseByReader(event.target)
        else if (-down > sideways) resumeAtTail(event.target)
      }
      lastTouchRef.current = next
    },
    [pauseByReader, resumeAtTail],
  )

  const clearTouchPosition = useCallback(() => {
    lastTouchRef.current = null
  }, [])

  /* "latest" lands at once, from any distance, even mid-fling. A glide down
 would race the momentum a phone is still applying (WebKit puts written
 offsets back while it runs) and judder short of the end; so the fling is
 stopped first (a scroller with no overflow has nothing to fling, and the
 overflow comes back next frame), the offset is written outright, and for
 a moment after the tail is pinned by direct writes while the rows it
 landed on mount and their real heights move the end. */
  const handleJumpToLatest = useCallback(() => {
    arrivingRef.current = null
    didInitialScrollRef.current = true
    leavePlace()
    cancelTailAnimation()
    transitionTailState('following')
    const container = containerRef.current
    if (!container) return
    // Somebody who is writing goes on writing; from anywhere else the arrow
    // keys scroll the transcript now.
    if (!document.activeElement?.closest(TEXT_BOX)) {
      container.focus({ preventScroll: true })
    }
    landingUntilRef.current = performance.now() + JUMP_LANDING_MS
    container.style.overflowY = 'hidden'
    writeScrollTop(container, tailScrollTarget(container))
    requestAnimationFrame(() => {
      container.style.overflowY = ''
      if (tailStateRef.current !== 'following') return
      writeScrollTop(container, tailScrollTarget(container))
    })
  }, [cancelTailAnimation, leavePlace, transitionTailState, writeScrollTop])

  useFindMarks({
    open: finding,
    mounted: flatRows.length > 0,
    marks: findMarks,
    returnRef: returnFromFindRef,
    containerRef,
    contentRef,
    rowKeyOf: (messageId) => {
      const index = rowIndexById.get(messageId)
      return index === undefined ? undefined : flatRows[index]?.key
    },
    mountRow: setSteppedRow,
    onVisit: (opened) => {
      // Also a chat still opening: the hit is where it opens.
      giveUpPlace()
      pauseTailFollow()
      if (opened) takeHeights()
    },
    scrollTo: writeScrollTop,
    followEnd: handleJumpToLatest,
    isFollowing: useCallback(() => tailStateRef.current === 'following', []),
  })

  // Without the focus: the person goes on typing.
  useImperativeHandle(
    followEndRef,
    () => () => {
      giveUpPlace()
      const container = containerRef.current
      const state = tailStateRef.current
      if (!container || state === 'initializing') return
      // Find in page and a moved focus go up without a word of it.
      const away = tailDistanceFromBottom(container) > container.clientHeight
      if (state === 'following' && !away) return
      didInitialScrollRef.current = true
      cancelTailAnimation()
      transitionTailState('following')
      // Once, to where the end is now. The message then comes in as in any
      // chat, the list gliding while its bubble travels out of the composer.
      // A list still coasting on a phone is stopped first, as for "latest".
      container.style.overflowY = 'hidden'
      writeScrollTop(container, tailScrollTarget(container))
      requestAnimationFrame(() => {
        container.style.overflowY = ''
      })
    },
    [cancelTailAnimation, giveUpPlace, transitionTailState, writeScrollTop],
  )

  const jumpToCard = useCallback(
    (container: HTMLElement, card: HTMLElement) => {
      cancelTailAnimation()
      leavePlace()
      const end = tailScrollTarget(container)
      if (centeredTop(container, card) < end - TAIL_REARM_DISTANCE_PX) {
        // The scroll up to the card is a button's doing; the scroll handler
        // no longer reads direction, so pause here.
        transitionTailState('paused')
        scrollRowToCenter(container, card)
        return
      }
      // A card at the very end is the tail: what comes once it is answered is
      // followed. The follow loop goes there, so that nothing else moves the
      // list meanwhile; from far away it writes at once.
      if (end - container.scrollTop > container.clientHeight * 2) {
        landingUntilRef.current = performance.now() + JUMP_LANDING_MS
      }
      transitionTailState('following')
      scheduleTailFollow()
    },
    [
      cancelTailAnimation,
      leavePlace,
      scheduleTailFollow,
      scrollRowToCenter,
      transitionTailState,
    ],
  )

  // The steps open under the line that was clicked: following the tail would
  // carry it out of view. At the end all the same, the list goes on following.
  const handleToggleSteps = useStableCallback((markerId: string) => {
    cancelTailAnimation()
    transitionTailState('paused')
    // What was opened while the turn ran stays open when it ends.
    const turn = steps.get(markerId)
    const ids = new Set(turn?.messageIds)
    for (const row of allRows) {
      if (!rowEntryIds(row).some((id) => ids.has(id))) continue
      if (turn?.open) usedRowsRef.current.delete(row.key)
      else usedRowsRef.current.add(row.key)
    }
    toggleSteps(markerId)
    requestAnimationFrame(() => {
      const container = containerRef.current
      if (!container || tailStateRef.current !== 'paused') return
      if (tailDistanceFromBottom(container) <= TAIL_REARM_DISTANCE_PX) {
        transitionTailState('following')
      }
    })
  })

  const handleJumpToAction = useCallback(() => {
    const container = containerRef.current
    const content = contentRef.current
    if (!container || !content || !newestPendingApprovalId) {
      handleJumpToLatest()
      return
    }

    const approval = Array.from(
      content.querySelectorAll<HTMLElement>('[data-message-id]'),
    ).find((node) => node.dataset.messageId === newestPendingApprovalId)
    if (!approval) {
      handleJumpToLatest()
      return
    }

    revealInList(approval)
    jumpToCard(container, approval)

    const action = approval.querySelector<HTMLElement>(
      '[data-approval-actions] button:not([disabled])',
    )
    const focusTarget = action ?? approval
    focusTarget.focus({ preventScroll: true })
  }, [handleJumpToLatest, jumpToCard, newestPendingApprovalId])

  // Land on a waiting card: center it, flash it, and put focus on its first
  // control so the keyboard can answer at once. The next notice jump goes on
  // from here.
  const landOnQuestion = useCallback(
    (target: string) => {
      const container = containerRef.current
      const content = contentRef.current
      if (!container || !content) return
      setLandedQuestionId(target)
      // The card itself, or failing that the transcript row that holds it
      // (waiting rows are pinned, so it is mounted): a jump always lands.
      const index = rowIndexById.get(target)
      const rowKey = index === undefined ? undefined : flatRows[index]?.key
      const card =
        questionCardNode(content, target) ??
        Array.from(
          content.querySelectorAll<HTMLElement>('[data-message-row]'),
        ).find(
          (node) =>
            rowKey !== undefined &&
            node.dataset.messageRow?.split(' ').includes(rowKey),
        )
      if (!card) {
        if (index !== undefined) {
          cancelTailAnimation()
          leavePlace()
          transitionTailState('paused')
          virtualizer.scrollToIndex(index, { align: 'center' })
        }
        return
      }
      revealInList(card)
      jumpToCard(container, card)
      // The answer controls first: the card's own header toggle comes before
      // them in the DOM, and landing there would not let the keyboard answer.
      const control =
        card.querySelector<HTMLElement>(
          'input:not([disabled]), textarea:not([disabled]), select:not([disabled])',
        ) ?? card.querySelector<HTMLElement>('button:not([disabled])')
      ;(control ?? card).focus({ preventScroll: true })
      if (typeof card.animate === 'function' && !reducedMotionRef.current) {
        card.animate(
          [
            {
              backgroundColor:
                'color-mix(in srgb, currentColor 6%, transparent)',
            },
            { backgroundColor: 'transparent' },
          ],
          { duration: 900, easing: 'ease-out' },
        )
      }
    },
    [
      cancelTailAnimation,
      flatRows,
      jumpToCard,
      leavePlace,
      rowIndexById,
      transitionTailState,
      virtualizer,
    ],
  )

  // Read through refs, so the actions keep one identity and a new target
  // does not re-report an unchanged state.
  const landOnQuestionRef = useRef(landOnQuestion)
  landOnQuestionRef.current = landOnQuestion
  const nextQuestionRef = useRef(offscreenQuestions.target)
  nextQuestionRef.current = offscreenQuestions.target
  const questionJumps = useMemo<QuestionJumps>(
    () => ({
      next: () => {
        const target = nextQuestionRef.current
        if (target) landOnQuestionRef.current(target)
      },
      jumpTo: (id) => landOnQuestionRef.current(id),
    }),
    [],
  )
  // One further down, the way this button goes. One above has its own notice at
  // the composer, and the end stays one click away.
  const cardOutOfView =
    offscreenQuestions.count > 0 && offscreenQuestions.direction === 'down'
  useEffect(() => {
    onQuestionsOffscreen?.(offscreenQuestions, questionJumps)
  }, [offscreenQuestions, onQuestionsOffscreen, questionJumps])

  /* External landing (trace → "go to message"): center the requested row
 once it exists, then hand the request back to the owner. Tail following
 is paused first so a live tail can't yank the view back down; the flash
 gives the jump a visible landmark. Gated on hydration so it never
 centers against a partial history. */
  const focusAppliedRef = useRef<string | null>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: message arrival is the retry trigger while the target row hasn't rendered yet.
  useEffect(() => {
    if (!focusMessageId) {
      focusAppliedRef.current = null
      return
    }
    if (!transcriptHydrated || focusAppliedRef.current === focusMessageId) {
      return
    }
    const container = containerRef.current
    const content = contentRef.current
    if (!container || !content) return
    // `data-message-row` is the transcript-row identity (top-level rows,
    // group items, group summaries) — not `data-message-id`, which is the
    // card-level attribute the approval jump uses. A row that absorbed a
    // observer notification carries both entry ids, space-separated.
    const rowId = foldKeyById.get(focusMessageId) ?? focusMessageId
    const node = Array.from(
      content.querySelectorAll<HTMLElement>('[data-message-row]'),
    ).find((el) => el.dataset.messageRow?.split(' ').includes(rowId))
    if (!node) return
    focusAppliedRef.current = focusMessageId
    cancelTailAnimation()
    didInitialScrollRef.current = true
    transitionTailState('paused')
    // The request is handed back below; the row must outlive it to be landed on.
    pinRow(topLevelRowKey(node))
    arrivingRef.current = isOpening(node)
      ? { row: node, until: performance.now() + ARRIVE_MS }
      : null
    if (openingRef.current) {
      openAt(() => scrollRowToCenter(container, node, true))
    } else {
      leavePlace()
      scrollRowToCenter(container, node)
    }
    flashRow(node)
    onFocusMessageHandled?.()
  }, [
    focusMessageId,
    foldKeyById,
    transcriptHydrated,
    messages,
    onFocusMessageHandled,
    cancelTailAnimation,
    flashRow,
    leavePlace,
    openAt,
    pinRow,
    scrollRowToCenter,
    transitionTailState,
  ])

  const waitingSpace = spaceAbove(flatRows.at(-1), 'waiting')
  if (
    allMessages.length === 0 &&
    header === undefined &&
    !queue &&
    !isThinking &&
    transcriptHydrated
  ) {
    return (
      <EmptyState
        {...resolveEmptyState(
          ctx,
          density,
          onConfigureProvider,
          {
            workingDir,
            onWorkingDirChange,
            workingDirError,
            defaultWorkingDir,
            worktreePicker,
            workingDirNoProject,
            workingDirPending,
            welcome,
          },
          ownModelList,
        )}
        wrapHero={(hero) => (
          <OrNoProjects chatId={sessionId}>{hero}</OrNoProjects>
        )}
      />
    )
  }

  const listPad = sideChat
    ? 'px-3 pt-(--chat-list-top) pb-5 @2xl:px-4 @2xl:pb-6'
    : 'px-3 pt-(--chat-list-top) pb-5 @2xl:px-12 @2xl:pb-6'

  // Two bubbles stand close when nothing is drawn between them: no quote over
  // the second, no worker's blocks and no upload under the first. A message of
  // only blocks, or the line that a summary was asked for, has no bubble.
  const bubbleOf = (flat: FlatTimelineRow | undefined) => {
    if (!isOwnMessageRow(flat)) return null
    const { content, attachments, upload } = flat.message
    if (sideChat && isSummaryPrompt(content)) return null
    const quoted = sideQuotes
      ? splitQuotedMessage(content, sideQuotes.quotes)
      : null
    const { prose, blocks } = splitMessageBlocks(
      quoted ? quoted.rest : content,
      blockRenderers,
    )
    if (prose.trim() === '' && !attachments?.length) return null
    return { first: !quoted, last: !upload && blocks.length === 0 }
  }
  const joined = (
    above: FlatTimelineRow | undefined,
    below: FlatTimelineRow | undefined,
  ): boolean =>
    bubbleOf(above)?.last === true && bubbleOf(below)?.first === true
  const measureRow = windowed ? virtualizer.measureElement : undefined
  // What stays doesn't count the rows on their way out, or it would move once
  // more when they are gone.
  const isLeaving = (flat: FlatTimelineRow | undefined) =>
    flat !== undefined && flat.kind !== 'fold' && flat.leaving === true
  const isUnderFold = (index: number) => {
    let above = index - 1
    if (!isLeaving(flatRows[index])) while (isLeaving(flatRows[above])) above--
    return flatRows[above]?.kind === 'fold'
  }
  const renderFlatRow = (flat: FlatTimelineRow, index: number) => (
    <KeptRow key={flat.key}>{renderRow(flat, index)}</KeptRow>
  )
  const renderRow = (flat: FlatTimelineRow, index: number) => {
    if (flat.kind === 'fold') {
      return (
        <LiveTimelineRow
          key={flat.key}
          rowRef={measureRow}
          rowIndex={index}
          messageRow={flat.key}
          animate={false}
        >
          <FoldLine
            label={flat.label}
            open={flat.open}
            onToggle={later(toggleFold, flat.key, flat.open)}
          />
        </LiveTimelineRow>
      )
    }
    if (flat.kind === 'activity-group') {
      return (
        <LiveTimelineRow
          key={flat.key}
          rowRef={measureRow}
          rowIndex={index}
          space={spaceAbove(flatRows[index - 1], flat)}
          leaving={flat.leaving}
          afterFold={isUnderFold(index)}
          messageRow={flat.key}
          // Activity children own their stagger; animating the whole
          // group too would double-transform rich worker surfaces.
          animate={false}
          staggerIndex={flat.staggerIndex}
        >
          <FunctionCallGroup
            row={flat.row}
            kept={flat.kept}
            renderers={renderers}
            registrations={registrations}
            reducedMotion={reducedMotion}
            livePhaseChildKeys={livePresentationKeys}
            turnsWorked={times.worked}
            keepsEveryCall={reduced}
            agentMovedOn={agentMovedPast(
              flatRows,
              index,
              turnVisualPhase !== 'idle',
            )}
            readerIsIn={readerIsIn}
            defaultOpenCalls={defaultOpenCalls}
            focusMessageId={focusMessageId}
            awaitingQuestionIds={awaitingQuestionSet}
            onLoadActivityEntries={onLoadActivityEntries}
            onShowObservers={onShowObservers}
            onResolveApproval={onResolveApproval}
            onAlwaysAllow={onAlwaysAllow}
            onAnswerHeldCall={onAnswerHeldCall}
            onResolveFilesystemAccess={onResolveFilesystemAccess}
            onManageFilesystemAccess={onManageFilesystemAccess}
            workingDir={workingDir}
            sessionId={sessionId}
            agentName={agentName}
          />
        </LiveTimelineRow>
      )
    }

    if (flat.kind === 'summary') {
      const summary = flat.message
      const calls = fcallsByAssistant.get(summary.id)
      const copyText =
        summary.content || calls?.length
          ? later(assistantCopyText, summary.content, calls ?? [], redactFor)
          : undefined
      return (
        <LiveTimelineRow
          key={flat.key}
          rowRef={measureRow}
          rowIndex={index}
          space={spaceAbove(flatRows[index - 1], flat)}
          goesOn={isWorkRow(flatRows[index + 1])}
          leaving={flat.leaving}
          afterFold={isUnderFold(index)}
          messageRow={flat.key}
          animate={!reducedMotion && livePresentationKeys.has(summary.id)}
          staggerIndex={flat.staggerIndex}
        >
          <Message
            message={summary}
            sessionId={sessionId}
            copyText={copyText}
            agentName={agentName}
            showHeader={headerIds.has(summary.id)}
            turnDurationMs={turnDurationMs(allMessages, summary.id)}
            changedFiles={changedFilesFromCalls(calls ?? [])}
            revealOnMount={
              !reducedMotion && livePresentationKeys.has(summary.id)
            }
          />
        </LiveTimelineRow>
      )
    }

    const m = flat.message
    const hiddenSteps = steps.get(m.id)
    if (hiddenSteps) {
      return (
        <LiveTimelineRow
          key={flat.key}
          rowRef={measureRow}
          rowIndex={index}
          messageRow={flat.key}
          animate={false}
        >
          <FoldLine
            label={stepsLabel(hiddenSteps)}
            open={hiddenSteps.open}
            onToggle={later(handleToggleSteps, m.id)}
          />
        </LiveTimelineRow>
      )
    }
    // Assistant turns copy their prose plus the calls that follow them;
    // the thunk defers building that string until the copy click. Left
    // undefined when the turn has nothing to copy (no prose, no calls)
    // so the header shows no copy affordance.
    const calls =
      m.role === 'assistant' ? fcallsByAssistant.get(m.id) : undefined
    const copyText =
      m.role === 'assistant' && (m.content || calls?.length)
        ? later(assistantCopyText, m.content, calls ?? [], redactFor)
        : undefined
    return (
      <LiveTimelineRow
        key={flat.key}
        rowRef={measureRow}
        rowIndex={index}
        space={spaceAbove(flatRows[index - 1], flat)}
        goesOn={isProseRow(flat) && isWorkRow(flatRows[index + 1])}
        afterOwn={joined(flatRows[index - 1], flat)}
        beforeOwn={joined(flat, flatRows[index + 1])}
        leaving={flat.leaving}
        afterFold={isUnderFold(index)}
        afterObserverFire={
          isObserverFireRow(flat) && isObserverFireRow(flatRows[index - 1])
        }
        messageRow={flat.key}
        animate={
          !reducedMotion &&
          livePresentationKeys.has(m.id) &&
          // These live surfaces own their internal reveal; wrapping
          // them in a second translate/fade would compound motion.
          m.role !== 'thought' &&
          !(m.role === 'assistant' && m.streaming) &&
          // A sent message forms out of the composer (composer-handoff);
          // a second rise under it would read as two arrivals.
          !(m.role === 'user' && hasComposerHandoff(m.id))
        }
        staggerIndex={flat.staggerIndex}
        className={cn(m.role === 'thought' && 'chat-thought-row')}
      >
        <Message
          message={m}
          spawnContext={spawnContext}
          agentName={agentName}
          showHeader={m.role === 'assistant' ? headerIds.has(m.id) : undefined}
          waitingOnPerson={awaitingQuestionSet.has(m.id)}
          sessionId={sessionId}
          turnDurationMs={
            m.role === 'assistant' ? turnDurationMs(allMessages, m.id) : null
          }
          changedFiles={
            m.role === 'assistant'
              ? changedFilesFromCalls(calls ?? [])
              : undefined
          }
          messageFolds={expandedGroupsRef.current}
          onMessageFold={holdPlace}
          revealed={focusMessageId === m.id}
          copyText={copyText}
          revealOnMount={
            !reducedMotion &&
            m.role === 'assistant' &&
            livePresentationKeys.has(m.id)
          }
          defaultOpenCalls={defaultOpenCalls}
          onResolveApproval={onResolveApproval}
          onAlwaysAllow={onAlwaysAllow}
          onAnswerHeldCall={onAnswerHeldCall}
          onResolveFilesystemAccess={onResolveFilesystemAccess}
          onManageFilesystemAccess={onManageFilesystemAccess}
          workingDir={workingDir}
          registration={registrations.get(m.id)}
        />
      </LiveTimelineRow>
    )
  }

  return (
    <div className="chat-picture-ground relative flex min-h-0 min-w-0 flex-1">
      <ImageViewer
        open={zoomedImage !== null}
        onOpenChange={(next) => {
          if (!next) setZoomedImage(null)
        }}
        src={zoomedImage?.src}
        alt={zoomedImage?.alt ?? 'image'}
      />
      <section
        ref={listRef}
        data-message-list=""
        data-tail-scroll={tailState}
        data-turn-phase={turnVisualPhase}
        aria-label="conversation messages"
        tabIndex={-1}
        data-transcript-opening={opening ? '' : undefined}
        className={cn(
          // Scroll anchoring is off: the prepend restoration above is the one
          // adjustment, and it must not add to the browser's own.
          'conversation-transcript min-h-0 min-w-0 flex-1 overflow-y-auto [overflow-anchor:none] focus-visible:ring-3 focus-visible:outline-none focus-visible:outline-inset focus-visible:ring-ring/50',
          // Opacity, not display or visibility: the veiled list keeps its
          // layout so the tail jump and the settle happen for real behind it,
          // and opacity composites the whole subtree, whereas `visibility:
          // hidden` is only inherited: the status glyph/copy layers switch
          // themselves to `visibility: visible` and showed through.
          opening && 'pointer-events-none opacity-0',
          listPad,
        )}
        onScroll={handleScroll}
        // A list of calls in here scrolls by itself, and can hide a question.
        onScrollCapture={checkQuestions}
        onCopy={copyMarkedMarkdown}
        onClickCapture={(event) => {
          pinInteractedRow(event)
          const target = event.target as Element
          const key = topLevelRowKey(target)
          if (key && !target.closest('[data-approval-actions]')) {
            usedRowsRef.current.add(key)
          }
          // To a footnote or a heading: a reply that grows stays where it is.
          if ((event.target as Element).closest('a[href^="#"]')) {
            pauseTailFollow()
          }
        }}
        onFocusCapture={pinInteractedRow}
        onClick={(event) => {
          if (event.defaultPrevented) return
          const zoom = imageZoomTarget(event.target)
          if (zoom) setZoomedImage(zoom)
        }}
        onKeyDown={(event) => {
          if (event.defaultPrevented) return
          if (actsInField(event.target, event.key)) return
          // With Alt, Page Up and Page Down go from turn to turn.
          if (event.altKey && event.key.startsWith('Page')) return
          // The keys the browser scrolls a focused list up with.
          if (
            event.key === 'ArrowUp' ||
            event.key === 'PageUp' ||
            event.key === 'Home' ||
            (event.key === ' ' && event.shiftKey)
          ) {
            if (!event.repeat) touchedForOlder()
            pauseByReader(event.target)
            return
          }
          if (
            event.key === 'ArrowDown' ||
            event.key === 'PageDown' ||
            event.key === 'End' ||
            // On a button or a link it presses that.
            (event.key === ' ' && event.target === event.currentTarget)
          ) {
            resumeAtTail(event.target)
            return
          }
          if (event.key !== 'Enter' && event.key !== ' ') return
          const zoom = imageZoomTarget(event.target)
          if (!zoom) return
          event.preventDefault()
          setZoomedImage(zoom)
        }}
        onLoadCapture={handlePictureLoad}
        onWheel={handleWheel}
        onMouseDown={handleMouseDown}
        onTouchStart={handleTouchStart}
        onTouchMove={handleTouchMove}
        onTouchEnd={clearTouchPosition}
        onTouchCancel={clearTouchPosition}
      >
        {windowed && !opening && !sideChat ? (
          <TranscriptMinimap
            stepRef={turnStepRef}
            containerRef={containerRef}
            contentRef={contentRef}
            virtualizer={virtualizer}
            rows={flatRows}
            onJump={jumpToRow}
          />
        ) : null}
        <div
          ref={contentRef}
          className="chat-message-stack mx-auto flex flex-col mt-[var(--chat-held,0px)]"
          style={
            held === 0
              ? undefined
              : ({ '--chat-held': `${-held}px` } as CSSProperties)
          }
        >
          {header}
          {printing && history?.hasMore ? (
            <p className="hidden pb-4 font-sans text-xs text-ink-faint print:block">
              This chat begins earlier. Its older messages weren’t loaded and
              aren’t printed.
            </p>
          ) : null}
          {copying && history?.hasMore ? (
            <p className="pb-4 font-sans text-xs text-ink-faint">
              This chat begins earlier. Its older messages weren’t loaded and
              aren’t copied.
            </p>
          ) : null}
          {history && messages.length > 0 ? (
            <HistoryEdgeRow
              ref={topSentinelRef}
              history={history}
              startedBy={startedBy}
              onLoadOlder={onLoadOlder}
            />
          ) : null}
          <KeptOpenContext value={keptOpen}>
            <LetGoOfEndContext value={pauseTailFollow}>
              {virtualItems
                ? rowsWithSpacers(
                    virtualItems,
                    virtualizer.getTotalSize(),
                    (index) => renderFlatRow(flatRows[index], index),
                    (key, slot) => <TranscriptSpacer key={key} slot={slot} />,
                    held,
                  )
                : flatRows.map(renderFlatRow)}
            </LetGoOfEndContext>
          </KeptOpenContext>
          {setupCard}
          {waitingMounted ? (
            <div
              className="chat-waiting-slot"
              data-active={Boolean(isThinking)}
              data-space-above={waitingSpace}
              style={
                {
                  '--space-above':
                    waitingSpace === undefined
                      ? undefined
                      : `${waitingSpace}rem`,
                } as CSSProperties
              }
              aria-hidden={!isThinking}
              inert={!isThinking ? true : undefined}
            >
              <div className="chat-waiting-slot-inner">
                <ModelWaitingIndicator
                  label={
                    waitingOnPerson
                      ? thinkingDetail
                      : (activity ?? thinkingDetail)
                  }
                  active={Boolean(isThinking)}
                  calm={waitingOnPerson}
                  turnKey={turnKey}
                />
              </div>
            </div>
          ) : null}
          {now}
          {queue ? (
            // While a reply comes in, the chat glides after what a reply adds, and
            // the queue's buttons would move away from the pointer. Stuck to
            // the edge they stand where they end up, and the text comes out
            // from behind them. Otherwise, and scrolled up, it is in its place in
            // the chat: what somebody looks for there is not covered.
            <div
              data-queue=""
              className={cn(
                turnVisualPhase !== 'idle' &&
                  tailState !== 'paused' &&
                  'sticky bottom-0 z-1 bg-panel',
              )}
            >
              {queue}
            </div>
          ) : null}
        </div>
      </section>
      {opening ? (
        // The same skeleton as ChatPanel's "conversation not yet loaded"
        // state, so the two waits read as one to the reader.
        <div
          data-transcript-loading=""
          aria-live="polite"
          className={cn(
            'pointer-events-none absolute inset-0 overflow-hidden transition-opacity duration-[var(--motion-duration-control)]',
            openingIndicator ? 'opacity-100' : 'opacity-0',
          )}
        >
          <SavedChat end={savedEnd} sideChat={sideChat} />
        </div>
      ) : null}
      {tailState === 'paused' ? (
        <div className="absolute bottom-3 left-1/2 z-10 -translate-x-1/2">
          <JumpPill
            tone={hasPendingApproval || cardOutOfView ? 'warn' : 'default'}
            onClick={
              hasPendingApproval
                ? handleJumpToAction
                : cardOutOfView
                  ? questionJumps.next
                  : handleJumpToLatest
            }
            aria-label={
              hasPendingApproval || cardOutOfView
                ? 'waits for you: jump to it'
                : `Scroll to end${nowSummary ? `: ${nowSummary}` : ''}${queuedCount > 0 ? `, ${queuedCount} queued` : ''}`
            }
            icon={<ChevronDown aria-hidden="true" />}
          >
            {hasPendingApproval || cardOutOfView
              ? 'Waits for you'
              : queuedCount > 0
                ? `${nowSummary ?? 'Scroll to end'} · ${queuedCount} queued`
                : (nowSummary ?? 'Scroll to end')}
          </JumpPill>
        </div>
      ) : null}
    </div>
  )
}

/** Stands in for unmounted rows; a flex child, so it brings one gap itself. */
function TranscriptSpacer({ slot }: { slot: number }) {
  return (
    <div
      aria-hidden="true"
      data-transcript-spacer=""
      style={{ height: `max(0px, calc(${slot}px - var(--chat-stack-gap)))` }}
    />
  )
}

/**
 * The row above the first message: the top edge of the loaded window. It
 * keeps one fixed height whatever it says, so switching from "loading" to a
 * loaded page does not itself move the content the prepend restoration is
 * measuring. It also carries the infinite-scroll sentinel (the forwarded
 * ref), which therefore sits exactly at the edge of what is loaded.
 */
const HistoryEdgeRow = forwardRef<
  HTMLDivElement,
  {
    history: NonNullable<Conversation['history']>
    startedBy?: string | StartedByChat
    onLoadOlder?: () => void
  }
>(function HistoryEdgeRow({ history, startedBy, onLoadOlder }, ref) {
  const state = history.loadingOlder
    ? 'loading'
    : history.error
      ? 'error'
      : history.hasMore
        ? 'more'
        : 'beginning'
  return (
    <div
      ref={ref}
      data-history-edge={state}
      className="flex h-6 items-center justify-center font-mono text-meta text-ink-ghost"
      aria-live="polite"
    >
      {state === 'loading' ? (
        <span className="animate-pulse">loading earlier messages…</span>
      ) : state === 'error' ? (
        <span className="flex items-center gap-2">
          <span className="text-warn">earlier messages failed to load</span>
          {onLoadOlder ? (
            <Pressable
              onClick={onLoadOlder}
              className={HISTORY_EDGE_BUTTON_CLASS}
            >
              retry
            </Pressable>
          ) : null}
        </span>
      ) : state === 'beginning' && startedBy ? (
        typeof startedBy === 'object' ? (
          // Not read out: the other chat's new name is no news of this one.
          <span aria-live="off" className="flex min-w-0 max-w-full">
            <span className="shrink-0 whitespace-pre">Started by </span>
            <ChatName
              sessionId={startedBy.sessionId}
              fallbackTitle={startedBy.title}
            />
          </span>
        ) : (
          <span className="truncate" title={startedBy}>
            {startedBy ?? 'beginning of conversation'}
          </span>
        )
      ) : state === 'more' && onLoadOlder ? (
        // The explicit path to older history: the only one when the page is
        // too short to scroll, and a visible promise that nothing loads on
        // its own while the reader sits at the tail.
        <Pressable onClick={onLoadOlder} className={HISTORY_EDGE_BUTTON_CLASS}>
          load earlier messages
        </Pressable>
      ) : null}
    </div>
  )
})

interface FunctionCallGroupProps {
  row: TimelineActivityGroupRow
  /** By id, what a closed fold leaves in sight: only that, and no line that
   *  counts it. */
  kept?: ReadonlySet<string>
  renderers: ReturnType<typeof useFunctionCallRenderers>
  registrations: ReadonlyMap<string, ObserverRegistration>
  reducedMotion: boolean
  livePhaseChildKeys: ReadonlySet<string>
  /** How long each turn took, by its first call (`turnTimes`). */
  turnsWorked: TurnTimes['worked']
  /** The detail level already left out what a fold would: nothing folds. */
  keepsEveryCall: boolean
  /** The turn ended, or something other than a thought came after this batch. */
  agentMovedOn: boolean
  readerIsIn: (element: HTMLElement | null) => boolean
  defaultOpenCalls?: boolean
  onResolveApproval?: MessageListProps['onResolveApproval']
  onAlwaysAllow?: MessageListProps['onAlwaysAllow']
  onAnswerHeldCall?: MessageListProps['onAnswerHeldCall']
  onResolveFilesystemAccess?: MessageListProps['onResolveFilesystemAccess']
  onManageFilesystemAccess?: MessageListProps['onManageFilesystemAccess']
  workingDir?: string | null
  sessionId?: string
  agentName?: string
  /** External landing target — a hidden matching item expands the group. */
  focusMessageId?: string | null
  /** Waiting question cards: shown even while the batch is folded, so the
   *  composer's notice always has a card to land on. */
  awaitingQuestionIds?: ReadonlySet<string>
  onLoadActivityEntries?: MessageListProps['onLoadActivityEntries']
  onShowObservers?: MessageListProps['onShowObservers']
}

function useDwelledActivityKeys(
  desiredKeys: ReadonlySet<string>,
  reducedMotion: boolean,
): ReadonlySet<string> {
  const signature = `${reducedMotion ? 'reduced' : 'motion'}\u0000${[
    ...desiredKeys,
  ].join('\u0000')}`
  const [presenceState, setPresenceState] = useState(() => ({
    desiredKeys: new Set(desiredKeys) as ReadonlySet<string>,
    retainedKeys: new Set(desiredKeys) as ReadonlySet<string>,
    signature,
  }))
  const timersRef = useRef(new Map<string, number>())
  let renderedPresenceState = presenceState

  if (presenceState.signature !== signature) {
    renderedPresenceState = {
      desiredKeys: new Set(desiredKeys),
      retainedKeys: reducedMotion
        ? new Set(desiredKeys)
        : new Set([...presenceState.retainedKeys, ...desiredKeys]),
      signature,
    }
    setPresenceState(renderedPresenceState)
  }

  useEffect(() => {
    if (reducedMotion) {
      for (const timer of timersRef.current.values()) window.clearTimeout(timer)
      timersRef.current.clear()
      return
    }

    for (const key of renderedPresenceState.desiredKeys) {
      const timer = timersRef.current.get(key)
      if (timer === undefined) continue
      window.clearTimeout(timer)
      timersRef.current.delete(key)
    }
    for (const key of renderedPresenceState.retainedKeys) {
      if (
        renderedPresenceState.desiredKeys.has(key) ||
        timersRef.current.has(key)
      ) {
        continue
      }
      const timer = window.setTimeout(() => {
        timersRef.current.delete(key)
        setPresenceState((current) => {
          if (current.desiredKeys.has(key) || !current.retainedKeys.has(key)) {
            return current
          }
          const next = new Set(current.retainedKeys)
          next.delete(key)
          return { ...current, retainedKeys: next }
        })
      }, ACTIVITY_RESULT_DWELL_MS)
      timersRef.current.set(key, timer)
    }
  }, [reducedMotion, renderedPresenceState])

  useEffect(
    () => () => {
      for (const timer of timersRef.current.values()) window.clearTimeout(timer)
      timersRef.current.clear()
    },
    [],
  )

  return renderedPresenceState.retainedKeys
}

/**
 * A sequence of agent calls reads as one phase: a line that counts the functions
 * it called, and the calls as lines under it; one call alone is its line. A
 * batch seen live opens in full until the agent moves past it; a settled batch
 * keeps the latest call plus any rich-display, approval, or live call visible,
 * and the header chevron restores every call in chronological order. The
 * assistant's intermediate prose stays normal prose after the lines and doubles
 * as the batch summary.
 */
function FunctionCallGroup({
  row,
  kept,
  renderers,
  registrations,
  reducedMotion,
  livePhaseChildKeys,
  turnsWorked,
  keepsEveryCall,
  agentMovedOn,
  readerIsIn,
  defaultOpenCalls,
  onResolveApproval,
  onAlwaysAllow,
  onAnswerHeldCall,
  onResolveFilesystemAccess,
  onManageFilesystemAccess,
  workingDir,
  sessionId,
  agentName,
  focusMessageId,
  awaitingQuestionIds,
  onLoadActivityEntries,
  onShowObservers,
}: FunctionCallGroupProps) {
  // Only the set of calls whose item runs: a notice that changes nothing
  // there does not redraw the group.
  const liveBackgroundCalls = useLiveBackgroundCalls()
  // A batch observed live opens in full: its rows arrive one by one and the
  // reader watches them settle. Once the agent moves past it, and for a settled
  // batch from the transcript, it folds to its latest call (plus anything a
  // renderer keeps on display) behind the header, where "Called 11 functions"
  // and a chevron say what is there.
  const live = row.items.some(
    (item) =>
      item.kind === 'function-call' &&
      (item.message.running === true || item.message.pendingApproval === true),
  )
  // A phase of nothing but observer activity counts what it observed; one
  // with calls in it says what it called.
  const observedOnly = row.items.every(
    (item) => item.kind === 'observer-activity',
  )
  const noun = observedOnly
    ? row.items.length === 1
      ? 'event'
      : 'events'
    : row.items.length === 1
      ? 'function'
      : 'functions'
  // Said on the turn's first batch. Turns that observers started can share
  // one: their times add up, once all of them are known.
  const turnMs = row.items.flatMap((item) => {
    const ms = turnsWorked.get(item.message.id)
    return ms === undefined ? [] : [ms]
  })
  const worked =
    turnMs.length > 0 && !turnMs.includes(null)
      ? `Worked for ${formatTurnDuration(turnMs.reduce<number>((sum, ms) => sum + (ms ?? 0), 0))}`
      : null
  const failedCount = row.items.filter(
    (item) =>
      item.kind === 'function-call' &&
      callFailed(renderers, {
        ...item.message,
        output: item.message.output ?? briefOutput(item.message.brief),
      }),
  ).length
  // Mounting settled means the window brought it back or history landed:
  // nothing in it is arriving, so nothing in it animates in.
  const [mountedSettled] = useState(!live)
  const {
    open: opened,
    set: setExpanded,
    choose,
    chosen,
    foundOpen,
  } = useKeptOpen(
    row.items.map((item) => `batch:${timelineActivityPresentationKey(item)}`),
    !!defaultOpenCalls || live,
  )
  const expanded = opened && !kept
  const sectionRef = useRef<HTMLElement>(null)
  const contentId = useId()
  const listRef = useRef<HTMLDivElement>(null)
  // A renderer that keeps its calls visible while the phase is collapsed
  // (`metadata.display`) is decided by function id alone for a placeholder:
  // there is nothing to `tryRender` yet, and the call must be fetched anyway
  // so the display can draw it.
  const hasDisplayRenderer = (functionId: string) =>
    renderers.some(
      (renderer) =>
        renderer.isMatch(functionId) && renderer.metadata?.display === true,
    )
  const bringsAnApp = useBringsAnApp()
  const latestItems = collapsedTimelineActivities(row.items, (call) => {
    if (keepsEveryCall || awaitingQuestionIds?.has(call.id)) return true
    // A call whose shell or monitor still runs keeps its chip or live card
    // in sight in a folded batch (acp-agents §3.4, §4).
    if (call.functionCallId && liveBackgroundCalls.has(call.functionCallId))
      return true
    // Observe receipts stay visible as durable activity receipts without
    // opting the engine renderer into the richer `display` presentation.
    if (call.functionId === 'harness::observe') return true
    // The picture of its app is what the call is there to show.
    if (bringsAnApp(call)) return true
    if (call.unloaded) return hasDisplayRenderer(call.functionId)

    const rendered = firstRendered(renderers, (renderer) => {
      if (!renderer.isMatch(call.functionId) || call.pendingApproval)
        return null
      return call.running
        ? (renderer.tryRenderRunning ?? renderer.tryRender)(call)
        : renderer.tryRender(call)
    })
    return Boolean(rendered?.renderer.metadata?.display)
  })
  const collapsedItems = kept
    ? row.items.filter((item) => kept.has(item.message.id))
    : latestItems
  const collapsedKeyValues = collapsedItems.map(timelineActivityPresentationKey)
  const collapsedKeys = new Set(collapsedKeyValues)
  // External landing (trace → "go to message"): a target hidden behind the
  // collapse must have a DOM row in the same render the request resolves, so
  // the reveal happens here, via the render-phase setState pattern. Latched
  // through `expanded` — not derived — so consuming the request doesn't
  // re-collapse the revealed row. An absorbed observer notification is this
  // row's transcript entry too, so it counts as a match.
  const ownsFocusTarget = (item: (typeof row.items)[number]) =>
    item.message.id === focusMessageId ||
    (item.kind === 'observer-activity' &&
      item.notification?.id === focusMessageId)
  // A run of observer events shows as an eye and a count that opens the side
  // panel. One event shows as itself: its text is the news.
  const rollsUp = observedOnly && !!onShowObservers && row.items.length > 1
  if (
    !expanded &&
    focusMessageId != null &&
    (rollsUp || !collapsedItems.some(ownsFocusTarget)) &&
    row.items.some(ownsFocusTarget)
  ) {
    // A landing needs the target's row on screen: the roll-up has none.
    setExpanded(true)
  }
  const toolList = useToolList(
    listRef,
    row.items.some(ownsFocusTarget) ? (focusMessageId ?? null) : null,
  )
  // A batch that ran live folds when it is over, as a reload would show it,
  // unless the reader chose or is in it. Read once, when it finishes. One that
  // mounted settled has nothing to fold: if open, a landing just revealed it.
  const over = !live && agentMovedOn
  // biome-ignore lint/correctness/useExhaustiveDependencies: fires when the batch finishes; the rest is read at that moment.
  useLayoutEffect(() => {
    if (!over || mountedSettled || defaultOpenCalls) return
    if (chosen()) return
    if (!toolList.isRead() && !readerIsIn(sectionRef.current)) {
      setExpanded(false)
    }
  }, [over])
  const hiddenCount = row.items.length - collapsedItems.length
  const canCollapse = hiddenCount > 0
  // Placeholders the collapsed view shows anyway are fetched by MessageList
  // when their page arrives. The rest wait for their card to open or "show
  // all"; the store dedupes ids still in flight.
  const unloadedCalls = row.items.flatMap((item) =>
    item.kind === 'function-call' && item.message.unloaded
      ? [item.message]
      : [],
  )
  const requestedEntryIdsRef = useRef(new Set<string>())
  // `retry` bypasses this group's once-per-id set: "show all" and a card
  // opening are explicit asks, and a placeholder still standing after an
  // earlier request means that fetch failed, so asking again is the retry.
  // The store dedupes ids still in flight, so a double click costs nothing.
  const requestEntries = (
    calls: readonly FunctionCallMessage[],
    retry = false,
    closed = false,
  ) => {
    if (!onLoadActivityEntries) return
    const ids = unloadedEntryIds(calls).filter(
      (id) => retry || !requestedEntryIdsRef.current.has(id),
    )
    if (ids.length === 0) return
    for (const id of ids) requestedEntryIdsRef.current.add(id)
    return closed
      ? onLoadActivityEntries(ids, { closed })
      : onLoadActivityEntries(ids)
  }
  // A placeholder the folded batch keeps in sight because its background
  // shell or monitor still runs: fetched once, so the row shows its title
  // and command, not a bare function id. (The batch's last call stays the
  // lazy skeleton it always was; `display` placeholders MessageList fetches.)
  // What a fold leaves in sight is read as well: it is there to be seen.
  // A batch found open again has nobody to press "show all", so it asks too.
  const keptUnloaded = expanded
    ? foundOpen
      ? unloadedCalls
      : []
    : collapsedItems.flatMap((item) =>
        item.kind === 'function-call' &&
        item.message.unloaded &&
        (kept ||
          (item.message.functionCallId !== undefined &&
            liveBackgroundCalls.has(item.message.functionCallId)))
          ? [item.message]
          : [],
      )
  const keptUnloadedSignature = keptUnloaded
    .map((call) => call.id)
    .join('\u0000')
  // biome-ignore lint/correctness/useExhaustiveDependencies: the ids' signature is the set's identity; requestEntries asks once per id.
  useEffect(() => {
    if (keptUnloaded.length > 0) void requestEntries(keptUnloaded)
  }, [keptUnloadedSignature])
  const toggleExpanded = () => {
    // One with its arguments and a brief has all a closed row shows.
    if (!expanded)
      requestEntries(
        unloadedCalls.filter((call) => !(call.brief && call.input)),
        true,
        true,
      )
    choose(!expanded)
  }
  const presentedKeyValues = expanded
    ? row.items.map(timelineActivityPresentationKey)
    : collapsedKeyValues
  // Track expanded rows as desired presence too. When “show latest” is
  // clicked, they then remain mounted for the closing track instead of
  // disappearing before their 1fr → 0fr transition can paint.
  const presentedKeys = new Set(presentedKeyValues)
  const retainedKeys = useDwelledActivityKeys(presentedKeys, reducedMotion)
  const presentedItems = row.items.map((item, index) => {
    const key = timelineActivityPresentationKey(item)
    const semanticVisible = expanded || collapsedKeys.has(key)
    const mounted = semanticVisible || retainedKeys.has(key)
    const ordinal = presentedKeyValues.indexOf(key)
    return { item, index, key, semanticVisible, mounted, ordinal }
  })

  // Consecutive observes fold into one "Observing N functions" row whose
  // second line names them all; one observe on its own stays itself.
  const presentedSegments: (typeof presentedItems)[] = []
  for (const entry of presentedItems) {
    const previous = presentedSegments.at(-1)
    const observe =
      entry.item.kind === 'function-call' && isObserveCall(entry.item.message)
    const previousObserve =
      previous?.[0].item.kind === 'function-call' &&
      isObserveCall(previous[0].item.message)
    if (previous && observe && previousObserve) previous.push(entry)
    else presentedSegments.push([entry])
  }
  const renderActivity = ({
    item,
    index,
    key,
  }: (typeof presentedItems)[number]) => {
    const message = item.message
    const notification =
      item.kind === 'observer-activity' ? item.notification : undefined
    return (
      <LiveTimelineRow
        // An item that absorbed its observer notification represents two
        // transcript entries; the row carries both ids.
        messageRow={
          notification ? `${message.id} ${notification.id}` : message.id
        }
        animate={!reducedMotion && livePhaseChildKeys.has(key)}
        staggerIndex={index}
      >
        <Message
          message={message}
          sessionId={sessionId}
          agentName={agentName}
          observerNotification={notification}
          registration={
            registrations.get(message.id) ??
            (notification ? registrations.get(notification.id) : undefined)
          }
          defaultOpenCalls={defaultOpenCalls}
          waitingOnPerson={awaitingQuestionIds?.has(message.id) ?? false}
          onLoadDetails={
            item.kind === 'function-call'
              ? () => requestEntries([item.message], true)
              : undefined
          }
          onResolveApproval={onResolveApproval}
          onAlwaysAllow={onAlwaysAllow}
          onAnswerHeldCall={onAnswerHeldCall}
          onResolveFilesystemAccess={onResolveFilesystemAccess}
          onManageFilesystemAccess={onManageFilesystemAccess}
          workingDir={workingDir}
        />
      </LiveTimelineRow>
    )
  }

  if (rollsUp && !expanded) {
    return (
      <section ref={sectionRef} data-observer-rollup="">
        <ObserverRollup
          noun={noun}
          fires={row.items.map(({ message }) =>
            message.role === 'system' ? message.observer : undefined,
          )}
          onShow={onShowObservers}
        />
      </section>
    )
  }

  return (
    <section
      ref={sectionRef}
      onClickCapture={(event) => {
        // Opening or using a call is a choice to keep this batch open, or the
        // fold would discard it. Answering an approval is not: that is the
        // batch moving along, and it can fold like any other.
        const target = event.target as Element
        if (
          target.closest('.chat-activity-item') &&
          !target.closest('[data-approval-actions]')
        ) {
          choose(expanded)
        }
      }}
      className="chat-tool-group"
      data-function-call-group=""
      data-function-call-count={row.items.length}
      data-mounted-settled={mountedSettled ? '' : undefined}
      data-expanded={expanded}
      data-kept={kept ? '' : undefined}
      data-can-collapse={canCollapse}
      data-live={live}
    >
      <Pressable
        aria-expanded={expanded}
        aria-disabled={!canCollapse || undefined}
        aria-label={`${observedOnly ? 'Observed' : 'Agent called'} ${row.items.length} ${noun}${worked ? ` · ${worked}` : ''} · ${expanded ? 'show latest' : 'show all'}`}
        aria-controls={contentId}
        onClick={canCollapse ? toggleExpanded : undefined}
        tabIndex={canCollapse ? undefined : -1}
        className="chat-tool-group__head"
      >
        <TimelineActivityTrail
          kind={observedOnly ? 'observer-fired' : 'function'}
        />
        <span className="chat-tool-group__label">
          <span className="chat-call-disclosure-label">
            <span data-active={live} aria-hidden={!live}>
              {observedOnly ? 'Observing' : 'Calling'}
            </span>
            <span data-active={!live} aria-hidden={live}>
              {observedOnly ? 'Observed' : 'Called'}
            </span>
          </span>
          <AnimatedCount
            value={row.items.length}
            reducedMotion={reducedMotion}
          />
          {/* iii has functions, not "tools": the batch says what it called. */}
          <span>{noun}</span>
        </span>
        {worked ? (
          <span className="chat-tool-group__worked" data-turn-worked="">
            {worked}
          </span>
        ) : null}
        {failedCount > 0 ? (
          <span
            className="chat-tool-group__failed"
            data-failed-count={failedCount}
          >
            {failedCount} failed
          </span>
        ) : null}
        <ChevronDown
          aria-hidden="true"
          className="chat-tool-group__chevron size-4"
        />
      </Pressable>
      <div
        ref={listRef}
        id={contentId}
        className="chat-tool-group__list"
        onScroll={toolList.onScroll}
        data-function-call-group-calls=""
      >
        {presentedSegments.map((segment) => {
          const first = segment[0]
          const semanticVisible = segment.some((entry) => entry.semanticVisible)
          const mounted = segment.some((entry) => entry.mounted)
          const ordinal =
            segment.find((entry) => entry.semanticVisible)?.ordinal ?? -1
          return (
            // A run keeps its first member's key, so a lone observe that a
            // second one joins becomes the run without remounting its slot.
            <div
              key={first.key}
              className="chat-activity-item"
              data-visible={semanticVisible}
              data-mounted={mounted}
              data-stacked={ordinal > 0}
              data-archiving={mounted && !semanticVisible}
              aria-hidden={!semanticVisible}
              inert={!semanticVisible ? true : undefined}
            >
              <div className="chat-activity-item-inner">
                {!mounted ? null : segment.length === 1 ? (
                  renderActivity(first)
                ) : (
                  <ObserveRunCard
                    calls={segment.map(
                      (entry) => entry.item.message as FunctionCallMessage,
                    )}
                    defaultOpen={defaultOpenCalls}
                    forceOpen={segment.some(
                      ({ item }) =>
                        ownsFocusTarget(item) ||
                        (item.kind === 'function-call' &&
                          item.message.pendingApproval === true),
                    )}
                    onOpen={() =>
                      requestEntries(
                        segment.map(
                          (entry) => entry.item.message as FunctionCallMessage,
                        ),
                        true,
                      )
                    }
                  >
                    {segment.map((entry) => (
                      <Fragment key={entry.key}>
                        {renderActivity(entry)}
                      </Fragment>
                    ))}
                  </ObserveRunCard>
                )}
              </div>
            </div>
          )
        })}
      </div>
    </section>
  )
}

/** The call count rolls to its next value instead of being replaced. */
function AnimatedCount({
  value,
  reducedMotion,
}: {
  value: number
  reducedMotion: boolean
}) {
  return (
    <span className="chat-tool-group__count">
      <AnimatePresence initial={false} mode="popLayout">
        <motion.span
          key={value}
          initial={
            reducedMotion ? false : { y: 8, opacity: 0, filter: 'blur(2px)' }
          }
          animate={{ y: 0, opacity: 1, filter: 'blur(0px)' }}
          exit={
            reducedMotion
              ? undefined
              : { y: -8, opacity: 0, filter: 'blur(2px)' }
          }
          transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
        >
          {value}
        </motion.span>
      </AnimatePresence>
    </span>
  )
}

type ChatCtx = ReturnType<typeof useConversationsCtxOptional>

/**
 * Map harness presence + the model catalog (from ConversationsContext) onto an
 * `EmptyState` variant. Loading flags hold the `ready` hero so the first paint
 * never flashes an install/configure prompt before the probes resolve.
 */
export function resolveEmptyState(
  ctx: ChatCtx,
  density: 'route' | 'dock',
  onConfigureProvider?: () => void,
  directory?: Pick<
    EmptyStateProps,
    | 'workingDir'
    | 'onWorkingDirChange'
    | 'workingDirError'
    | 'defaultWorkingDir'
    | 'worktreePicker'
    | 'workingDirNoProject'
    | 'workingDirPending'
    | 'welcome'
  >,
  ownModelList = false,
): EmptyStateProps {
  if (!ctx) return { variant: 'ready', density, ...directory }

  const { harnessStatus, modelOptions, catalogLoading } = ctx
  const base: EmptyStateProps = {
    variant: 'ready',
    density,
    errorMessage: harnessStatus.error,
    action: harnessStatus.action ?? undefined,
    onInstallHarness: harnessStatus.install,
    onStartHarness: harnessStatus.start,
    onUpdateHarness: harnessStatus.updateAndStart,
    onRetryInstall: harnessStatus.retry,
    installNote: harnessStatus.note,
    onConfigureProvider,
    ...directory,
  }

  if (harnessStatus.error) return { ...base, variant: 'install-failed' }
  if (harnessStatus.installing) return { ...base, variant: 'installing' }
  if (harnessStatus.loading) return base
  // Declared in compose but down: an add would change nothing, so offer a
  // start (or an update and start) instead.
  if (harnessStatus.stopped) return { ...base, variant: 'harness-stopped' }
  if (!harnessStatus.present) return { ...base, variant: 'no-harness' }
  // iii's catalog says nothing about a chat that runs on another harness.
  if (ownModelList || catalogLoading) return base
  if (modelOptions.length === 0) return { ...base, variant: 'no-provider' }
  return base
}
