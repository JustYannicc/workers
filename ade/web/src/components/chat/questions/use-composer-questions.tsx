import {
  type ReactNode,
  type RefObject,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { useStableCallback } from '@/hooks/use-stable-callback'
import type { AskQuestion } from '@/lib/backend/ask-questions'
import type { ChatBackend } from '@/lib/backend/types'
import type { HarnessCapabilities } from '@/lib/harnesses'
import { offerAnswers } from '@/lib/question-hosts'
import type { Attachment } from '@/types/chat'
import type { ComposerProps } from '../Composer'
import {
  type AnswerDraft,
  draftKey,
  isClosed,
  readDraft,
  shownIndex,
  type Unsent,
  writeAnswer,
  writeDraft,
} from './answer-drafts'
import { answersWithFiles, changeFiles } from './answer-files'
import {
  ClosedQuestionNotice,
  ComposerQuestionActions,
  ComposerQuestionPanel,
} from './ComposerQuestion'
import type { MessageAddition } from './message-draft'
import { askAnswer, askAnswers, panelQuestion } from './pending-user-inputs'
import {
  setPendingUserInputCustomAnswer,
  togglePendingUserInputOptionSelection,
} from './pendingUserInput'
import { gateMessages } from './question-gate'
import { isAnswerBox } from './question-keys'
import { useAnswerDelivery } from './use-answer-delivery'
import { useInsertsIntoMessage } from './use-inserts-into-message'
import { useLanded, useSendKeyLetGo } from './use-question-closed'
import { useQuestionEntries } from './use-question-entries'
import { type ShownQuestion, useShownQuestion } from './use-shown-question'
import { useComposerTypingGuard } from './useComposerTypingGuard'

interface ComposerQuestionsOptions {
  backend: Pick<ChatBackend, 'questions' | 'onAskChanged'>
  sessionId: string
  /** The composer's address on the insert bus. */
  composerId: string
  /** The chat has a session and can be written in. */
  enabled: boolean
  /** Its transcript and saved draft are being read. Again after a lost
   *  connection, when that is no reason to take the question away. */
  loading: boolean
  /** Changes at a turn's start and end. */
  turnBoundary: unknown
  /** Goes up whenever the chat writes into the unsent message itself. */
  generation: number
  /** The chat itself is locked. */
  blocked: boolean
  /** Stop was clicked and hasn't landed yet. */
  stopping: boolean
  /** The chat's element (`data-chat-session-id`). */
  chatRef: RefObject<HTMLElement | null>
  /** A caret brings up a keyboard here. */
  touch: boolean
  capabilities: HarnessCapabilities
  /** Whether the chat's model sees pictures, when that is known. */
  seesPictures: () => boolean | undefined
  /** The chat's unsent message. */
  getMessage: () => { text?: string; attachments?: readonly Attachment[] }
  /** Put this at the end of it, in every open box of the chat. */
  addToMessage: (addition: MessageAddition) => void
  /** Send a message of its own, or hold it until the chat can. */
  sendMessage: (text: string) => void
  /** The message composer's own submit. */
  onSubmit: ComposerProps['onSubmit']
  /** Say this in the chat. */
  notify: (text: string) => void
  announce: (text: string) => void
}

interface ComposerQuestions {
  /** Whether a stored question has the composer. */
  asking: boolean
  /** Whether this question is the composer's to show, not a card's. */
  takes: (questionId: string) => boolean
  /** Goes right above the composer. */
  panel: ReactNode
  composerKey: string
  /** Laid over the chat's own composer props. */
  composer: Partial<ComposerProps>
}

const TOO_MANY_PICTURES =
  'Not all pictures fit into one answer. The agent gets the rest as files it can open.'

const filesStamp = (files: readonly Attachment[] = []) =>
  files.map((file) => file.id).join()

function placeholderFor(question: AskQuestion, sending: boolean): string {
  if (sending) return 'Submitting…'
  if (!question.freeText) return 'Choose an option above'
  if (question.options.length === 0) return 'Type your answer'
  return 'Type your own answer, or leave this blank to use the selected option'
}

/**
 * Gives the composer to the agent's open question. The unsent message steps
 * aside: it stays in the chat's draft while a composer of its own takes the
 * answer, and comes back the moment the question is closed. Works through what
 * every composer has: its seed on mount, its reports and its submit.
 */
export function useComposerQuestions(
  options: ComposerQuestionsOptions,
): ComposerQuestions {
  const { backend, sessionId, generation, chatRef, composerId } = options
  const [opened, setOpened] = useState(!options.loading)
  if (!opened && !options.loading) setOpened(true)
  const enabled = options.enabled && opened
  const { questions } = backend
  const addToMessage = useStableCallback(options.addToMessage)
  const sendMessage = useStableCallback(options.sendMessage)
  const notify = useStableCallback(options.notify)

  /** Unless another window already put it there. */
  const giveBack = useStableCallback((unsent: Unsent) => {
    const message = options.getMessage()
    const words = `\n\n${message.text?.trim() ?? ''}\n\n`
    const text = words.includes(`\n\n${unsent.text}\n\n`) ? '' : unsent.text
    const there = new Set(message.attachments?.map((file) => file.attachmentId))
    const attachments = unsent.attachments.filter(
      (file) => !file.attachmentId || !there.has(file.attachmentId),
    )
    if (text || attachments.length > 0) addToMessage({ text, attachments })
  })

  const guard = useComposerTypingGuard(chatRef)
  const { notice, forgetNotice, onEntries, deliver } = useAnswerDelivery({
    sessionId,
    giveBack,
    notify,
  })
  const { entries, failed, refresh } = useQuestionEntries({
    backend,
    sessionId,
    enabled,
    refreshKey: options.turnBoundary,
    onRead: onEntries,
  })
  const offered = enabled && !failed && questions !== undefined
  // By content: every read brings new objects for the same questions.
  const known = entries?.map((each) => each.questionId).join('\n') ?? ''
  useEffect(() => {
    if (!offered || !known) return
    return offerAnswers(sessionId, known.split('\n'))
  }, [offered, sessionId, known])

  const [reseeds, setReseeds] = useState(0)
  const { shown, read, waiting } = useShownQuestion({
    entries,
    enabled,
    guard,
    sessionId,
    chatRef,
    reseeds,
    touch: options.touch,
  })
  const { questionId, index, sending } = shown
  const entry = entries?.find((each) => each.questionId === questionId) ?? null
  const question = entry?.questions[index] ?? null
  const landed = useLanded(questionId, guard)
  useSendKeyLetGo(questionId, chatRef)
  const messageKept = useMessageKept(options.getMessage, questionId, generation)

  const words = question?.question
  const { announce } = options
  // biome-ignore lint/correctness/useExhaustiveDependencies: said once for each question, whatever it says.
  useEffect(() => {
    if (words) announce(`The agent asks: ${words}`)
  }, [questionId, index, words, announce])

  const takesMessages = useStableCallback(
    () =>
      enabled &&
      (entries ?? []).some(
        (each) =>
          each.phase === 'waiting' &&
          !each.waitsOnAgent &&
          !each.deliverTo &&
          !each.keepWorking &&
          !isClosed(draftKey(sessionId, each.questionId)),
      ),
  )
  const { onSend } = guard
  useLayoutEffect(
    () => gateMessages(sessionId, { takesMessages, show: onSend }),
    [sessionId, takesMessages, onSend],
  )

  useInsertsIntoMessage({
    composerId,
    asking: questionId !== null,
    waiting,
    addToMessage,
    sendMessage,
    notify,
  })
  const box = useAnswerBox(shown, sessionId, chatRef, setReseeds)

  /** On to the next question; the last one sends. */
  const advance = useStableCallback(() => {
    if (!entry || !questions) return
    const key = draftKey(sessionId, entry.questionId)
    const { answers, ...draft } = readDraft(key)
    const at = shownIndex({ ...draft, answers }, entry.questions)
    if (!askAnswer(entry.questions[at], answers[at])) return
    if (at < entry.questions.length - 1) {
      writeDraft(key, { index: at + 1, error: null })
      return
    }
    if (!askAnswers(entry.questions, answers)) {
      const open = entry.questions.findIndex(
        (q, i) => !askAnswer(q, answers[i]),
      )
      writeDraft(key, { index: open })
      return
    }
    const sees = options.seesPictures()
    onSend()
    void deliver(
      key,
      async () => {
        const { answers: sent, unseen } = await answersWithFiles(
          sessionId,
          key,
          entry,
          sees,
        )
        if (unseen > 0) notify(TOO_MANY_PICTURES)
        return sent
      },
      (sent) => questions.answer(sessionId, entry, sent ?? []),
    ).then(refresh)
  })

  const dismiss = useStableCallback(() => {
    if (!entry || !questions) return
    onSend()
    void deliver(
      draftKey(sessionId, entry.questionId),
      async () => null,
      () => questions.close(sessionId, entry),
    ).then(refresh)
  })

  const previous = useStableCallback(() => {
    if (!questionId) return
    const at = Math.max(index - 1, 0)
    writeDraft(draftKey(sessionId, questionId), { index: at, error: null })
  })

  const toggleOption = useStableCallback((id: string, label: string) => {
    if (!entry) return false
    const at = Number(id)
    const key = draftKey(sessionId, entry.questionId)
    const answer = readDraft(key).answers[at] ?? {}
    const text = answer.customAnswer?.trim() ?? ''
    const attachments = [...(answer.files ?? [])]
    // The option replaces what was written. That is the person's, so it goes
    // into their message instead of vanishing.
    const displaced = text !== '' || attachments.length > 0
    if (displaced) addToMessage({ text, attachments })
    writeAnswer(
      key,
      at,
      togglePendingUserInputOptionSelection(
        panelQuestion(entry.questions[at], at),
        answer,
        label,
      ),
      displaced,
    )
    return true
  })

  const takes = useCallback(
    (id: string) => offered && known.split('\n').includes(id),
    [offered, known],
  )

  if (!entry || !question) {
    // Whether a message would be taken for an answer isn't known yet.
    const unread = offered && entries === null
    return {
      asking: false,
      takes,
      panel: notice ? (
        <ClosedQuestionNotice onDismiss={forgetNotice}>
          {notice}
        </ClosedQuestionNotice>
      ) : null,
      composerKey: `message:${generation}`,
      composer: {
        onSubmit: (payload) => {
          forgetNotice()
          return options.onSubmit(payload)
        },
        ...(shown.focus === undefined ? {} : { autoFocus: shown.focus }),
        ...(waiting ? { heldSends: undefined, claimDraftSend: undefined } : {}),
        ...(unread ? { submitBlocked: true, holdSubmit: true } : {}),
        ...(landed ? { submitBlocked: true, holdSubmit: false } : {}),
      },
    }
  }

  const key = draftKey(sessionId, entry.questionId)
  // A composer that has just handed its text over reports the empty field it
  // leaves behind; by then another question, or none, is on screen.
  const isShown = () => read().stamp === shown.stamp
  const { capabilities } = options
  const placeholder = placeholderFor(question, sending)
  return {
    asking: true,
    takes,
    // Not the chat's own reasons to replace its composer: they write into the
    // message, which isn't here.
    composerKey: `question:${shown.stamp}`,
    panel: (
      <ComposerQuestionPanel
        draftKey={key}
        entry={entry}
        chatRef={chatRef}
        disabled={options.blocked}
        notice={notice}
        messageKept={messageKept}
        onToggleOption={toggleOption}
        onAdvance={advance}
        onDismiss={dismiss}
      />
    ),
    composer: {
      answerActions: (
        <ComposerQuestionActions
          draftKey={key}
          entry={entry}
          disabled={options.blocked}
          stopping={options.stopping}
          onPrevious={previous}
          onAdvance={advance}
        />
      ),
      initialText: shown.seed.customAnswer ?? '',
      onTextChange: (text) => {
        if (!isShown()) return
        box.current.text = text
        const answer = readDraft(key).answers[index] ?? {}
        if (text === (answer.customAnswer ?? '')) return
        writeAnswer(key, index, {
          files: answer.files,
          ...setPendingUserInputCustomAnswer(
            panelQuestion(question, index),
            answer,
            text,
          ),
        })
      },
      initialAttachments: [...(shown.seed.files ?? [])],
      syncedAttachments: undefined,
      onAttachmentsChange: (attachments, { reason }) => {
        if (!isShown()) {
          // Read from the disk only now, after the box was replaced.
          if (reason !== 'attach') return
          if (!isClosed(key) && entry.takesFiles) {
            changeFiles(sessionId, key, index, attachments)
            return
          }
          const there = options.getMessage().attachments ?? []
          const late = attachments.filter(
            (file) => !there.some((each) => each.id === file.id),
          )
          if (late.length > 0) addToMessage({ text: '', attachments: late })
          return
        }
        if (entry.takesFiles && question.freeText) {
          box.current.files = filesStamp(attachments)
          changeFiles(sessionId, key, index, attachments)
        } else if (attachments.length > 0) {
          // Dropped or pasted: there is no button for it.
          addToMessage({ text: '', attachments })
          setReseeds((count) => count + 1)
          notify('This answer takes no files. They are with your message.')
        }
      },
      onSubmit: advance,
      harnessControls: {
        ...capabilities,
        attachments:
          capabilities.attachments && entry.takesFiles && question.freeText,
      },
      // The message's: asking for a decided send uses it up, and a waiting
      // send must not go out as the answer.
      claimDraftSend: undefined,
      heldSends: undefined,
      queuedForEdit: undefined,
      onEditQueued: undefined,
      onReserveQueued: undefined,
      onReleaseQueued: undefined,
      onAbandonQueued: undefined,
      editQueuedRequest: undefined,
      blocked: options.blocked || sending || !question.freeText,
      submitBlocked: false,
      holdSubmit: false,
      queueWhileStreaming: true,
      idlePlaceholder: placeholder,
      ...(options.blocked ? {} : { blockedPlaceholder: placeholder }),
      showSuggestions: false,
      ...(shown.focus === undefined ? {} : { autoFocus: shown.focus }),
    },
  }
}

/**
 * What this view's answer box holds. The same question can be open in another
 * view of the chat: what was typed there shows here before the caret does, or
 * the next letter would save over it.
 */
function useAnswerBox(
  { stamp, questionId, index, seed }: ShownQuestion,
  sessionId: string,
  chatRef: RefObject<HTMLElement | null>,
  setReseeds: (next: (count: number) => number) => void,
): RefObject<{ text: string; files: string }> {
  const box = useRef({ text: '', files: '' })
  // biome-ignore lint/correctness/useExhaustiveDependencies: every new box starts with its seed.
  useLayoutEffect(() => {
    const { customAnswer = '', files }: AnswerDraft = seed
    box.current = { text: customAnswer, files: filesStamp(files) }
  }, [stamp, seed])
  useEffect(() => {
    if (questionId === null) return
    const onFocus = (event: FocusEvent) => {
      if (!isAnswerBox(event.target, chatRef.current)) return
      const { answers } = readDraft(draftKey(sessionId, questionId))
      const { customAnswer = '', files } = answers[index] ?? {}
      const same =
        customAnswer === box.current.text &&
        filesStamp(files) === box.current.files
      if (!same) setReseeds((count) => count + 1)
    }
    document.addEventListener('focusin', onFocus)
    return () => document.removeEventListener('focusin', onFocus)
  }, [questionId, index, sessionId, chatRef, setReseeds])
  return box
}

/** Whether an unsent message waits for the question to be done. */
function useMessageKept(
  getMessage: ComposerQuestionsOptions['getMessage'],
  questionId: string | null,
  generation: number,
): boolean {
  const [kept, setKept] = useState(false)
  const read = useStableCallback(getMessage)
  // biome-ignore lint/correctness/useExhaustiveDependencies: whatever writes into the message meanwhile moves the generation.
  useLayoutEffect(() => {
    if (questionId === null) return
    const { text, attachments } = read()
    setKept(Boolean(text?.trim() || attachments?.length))
  }, [questionId, generation, read])
  return kept
}
