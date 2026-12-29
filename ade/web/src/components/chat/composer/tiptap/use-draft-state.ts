import {
  type RefObject,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { uid } from '@/hooks/use-conversations'
import { TOUCH_FIRST_QUERY } from '@/hooks/use-media-query'
import {
  asFresh,
  type DraftAttachmentChange,
  type DraftPlaces,
  mergeSyncedAttachments,
} from '@/lib/attachments/draft-attachments'
import { waitsForItsMarks } from '@/lib/attachments/drawings'
import {
  attachmentsFromFiles,
  splitOversized,
} from '@/lib/attachments/from-files'
import { LONG_PASTE_NOTICE, longPaste } from '@/lib/attachments/long-paste'
import { withOwnNames } from '@/lib/attachments/names'
import { chipsInOrder } from '@/lib/attachments/placement'
import {
  fileFor,
  hasPromptOffsets,
  promptClipboardEntries,
  promptClipboardPayload,
  promptWords,
  readPromptClipboard,
  writePromptClipboard,
} from '@/lib/attachments/prompt-clipboard'
import {
  claimHeldFiles,
  onComposerAttach,
  onComposerFocusRequest,
  onComposerInsert,
  registerComposer,
} from '@/lib/composer-insert'
import { flushPlaces, registerPlaceKeeper } from '@/lib/composer-place'
import { errText } from '@/lib/errors'
import {
  keepUntilSaved,
  type StashedFile,
  type StashedPrompt,
  stashPrompt,
} from '@/lib/prompt-stash'
import type { Attachment } from '@/types/chat'
import { openDrawing } from '../../DrawOnDraft'
import {
  type HistoryNavResult,
  nextHistoryTarget,
  queuedTargetFor,
} from '../../queue-history'
import type { ComposerHost, ComposerSubmitPayload, SentPrompt } from '../host'
import { usePasteAsText } from '../use-paste-as-text'
import { isInCodeBlock } from './code-position'
import type { DraftEditorHandle } from './DraftEditor'
import { type ChipPlacement, type SentDraft, tellDraftLoaded } from './draft'
import { pastedText } from './paste'
import { leftBehind, stepPrompt } from './prompt-history'

async function stashedFile(
  { file, name, type, size, dataUrl, attachmentId, offset }: Attachment,
  sessionId: string | undefined,
): Promise<StashedFile> {
  const data =
    file ??
    (await fileFor({ name, type, size, dataUrl, attachmentId, sessionId }))
  if (!data) throw new Error(`${name} could not be read`)
  return { name, type, offset, data }
}

/** Pages that one ↑ looks through for a message of the person's. */
const MAX_PAGES = 8

/** Whether nothing of the message `was` is left at either end of `text`. */
function isAnother(text: string, was: string): boolean {
  return !text.includes(was.slice(0, 12)) && !text.includes(was.slice(-12))
}

function withoutOffset({ offset, ...attachment }: Attachment): Attachment {
  void offset
  return attachment
}

const WAITS_FOR_FILES = 'This goes out as soon as its files are here.'

/** A send that waits: what was written then, and the skills that were lit. */
interface HeldSend {
  text: string
  /** The person's Enter; false for an insert that asked to be sent. */
  own: boolean
  skills: readonly string[]
}

/**
 * Everything about the draft but its looks: the files in it, the queued
 * message being edited, and when a send goes. The rules are the host's
 * (`composer/host`), and each protects something a person wrote.
 */
export function useDraftState(
  host: ComposerHost,
  editorRef: RefObject<DraftEditorHandle | null>,
  /** The whole box, to tell whether anybody can see it. */
  shellRef: RefObject<HTMLDivElement | null>,
  /** The send lock is closed: nothing written here goes out. */
  sendLocked: boolean,
) {
  const { chat, draft, send } = host
  const sendLockedRef = useRef(sendLocked)
  sendLockedRef.current = sendLocked
  // Handlers outlive the render that made them; they read the host here.
  const hostRef = useRef(host)
  useLayoutEffect(() => {
    hostRef.current = host
  })

  const [notice, setNotice] = useState<string | null>(null)
  const textRef = useRef(draft.initialText ?? '')
  const [hasText, setHasText] = useState(textRef.current.trim() !== '')
  // A file's place counts for opening the draft only: the text can change.
  const [files, setFiles] = useState<Attachment[]>(() =>
    (draft.initialAttachments ?? []).map(withoutOffset),
  )
  const filesRef = useRef(files)
  const show = useCallback((next: Attachment[]) => {
    filesRef.current = next
    setFiles(next)
  }, [])

  // The picture that is being drawn on; the painted one takes its place under
  // an id of its own. Marks a composer before this one had to leave open it
  // again.
  const [drawnId, setDrawnId] = useState<string | null>(
    () => files.find(waitsForItsMarks)?.id ?? null,
  )
  const drawn = files.find((file) => file.id === drawnId)

  // The draft a send waits for: an Enter while the chat still loads, or an
  // answer with nowhere to go yet. Once it changes, it is the person's again.
  const waiting = useRef<HeldSend | null>(null)
  // The person's own send that waits, for the button to show it.
  const [waits, setWaits] = useState(false)
  const hold = useCallback((next: HeldSend | null) => {
    waiting.current = next
    setWaits(next?.own === true)
  }, [])

  // The queued message in the editor; `null` = the person's own draft.
  const browsedRef = useRef<string | null>(null)
  // The sent message in the box; the person's own again once they change it.
  const recalled = useRef<SentPrompt | null>(null)
  // ↑ for a message that isn't loaded yet: how many pages it may still take.
  const pagesLeft = useRef(0)
  // Each browse is numbered, so a late answer never settles a newer one.
  const browseCount = useRef(0)
  const browse = useCallback(
    (id: string | null) => {
      browseCount.current += 1
      browsedRef.current = id
      hold(null)
      hostRef.current.onBrowseQueued(id)
    },
    [hold],
  )

  const reportFiles = useCallback(
    (next: Attachment[], change: DraftAttachmentChange) => {
      show(next)
      hold(null)
      if (browsedRef.current === null) {
        hostRef.current.draft.onAttachmentsChange(next, change)
      }
    },
    [show, hold],
  )
  /** More files for the draft; one whose name is taken gets another. */
  const addFiles = useCallback(
    (arriving: Attachment[], present = filesRef.current) =>
      reportFiles([...present, ...withOwnNames(arriving, present)], {
        reason: 'attach',
      }),
    [reportFiles],
  )

  const blocked = chat.blocked || (send.streaming && !send.queueWhileStreaming)
  const canSend = !blocked && !send.submitBlocked && drawn === undefined
  const ready = canSend && host.models.selected !== null
  const readyRef = useRef(ready)
  readyRef.current = ready
  const canSendRef = useRef(canSend)
  canSendRef.current = canSend

  const clear = useCallback(() => {
    textRef.current = ''
    setHasText(false)
    editorRef.current?.load('')
  }, [editorRef])

  // How many pastes and drops still have files on their way, and the draft whose
  // send waits for them: without them it would be another message.
  const arriving = useRef(0)
  const waitsForFiles = useRef<HeldSend | null>(null)
  // The send came while an input method was writing a word: finishing that word
  // changes the draft, and is no change of mind.
  const sentInWord = useRef(false)
  // Another box has the draft once this one is gone. What comes late still
  // joins it through the host, but the words and the send are no longer ours.
  const gone = useRef(false)
  useLayoutEffect(() => {
    gone.current = false
    return () => {
      gone.current = true
      const waited = waiting.current?.own || waitsForFiles.current !== null
      waitsForFiles.current = null
      // Of an edited message of the queue `onAbandon` says it (below).
      if (waited && browsedRef.current === null) {
        hostRef.current.send.onHeldDropped('replaced')
      }
    }
  }, [])
  // Closing the send lock takes back a send that waits, also one that was
  // decided before the chat opened.
  useEffect(() => {
    if (!sendLocked) return
    hold(null)
    hostRef.current.send.claimDraftSend()
    if (waitsForFiles.current === null) return
    waitsForFiles.current = null
    setNotice(null)
  }, [sendLocked, hold])

  /** `held`: the skills that were lit when it was sent. One that lit up since
   *  stays here, one that was taken back since too. */
  const read = useCallback(
    (held?: readonly string[]): ComposerSubmitPayload => {
      // An unchanged draft keeps its own spelling, unless files sit in it:
      // their places are measured in the document's.
      const sent: SentDraft | undefined =
        filesRef.current.length > 0 ? editorRef.current?.read() : undefined
      const written = sent?.text ?? textRef.current
      const text = written.trim()
      const lead = written.length - written.trimStart().length
      const chips = sent?.chips ?? []
      // The first place of a chip that stands twice.
      const places = new Map([...chips].reverse().map((c) => [c.id, c.offset]))
      const inOrder = chipsInOrder(
        filesRef.current,
        chips.map((c) => c.id),
      )
      const skills = (editorRef.current?.skills() ?? []).filter(
        (id) => !held || held.includes(id),
      )
      return {
        text,
        ...(skills.length > 0 ? { skills } : {}),
        attachments: inOrder.map((file) => {
          const at = places.get(file.id)
          return at === undefined || text === ''
            ? file
            : { ...file, offset: Math.min(Math.max(at - lead, 0), text.length) }
        }),
      }
    },
    [editorRef],
  )

  const submit = useCallback(
    (
      beforeSend?: (message: ComposerSubmitPayload) => void,
      held?: readonly string[],
    ) => {
      if (sendLockedRef.current) return
      const { send: now, queue } = hostRef.current
      const payload = read(held)
      const empty = payload.text === '' && payload.attachments.length === 0
      const browsed = browsedRef.current
      const asked: HeldSend = {
        text: textRef.current,
        own: true,
        skills: payload.skills ?? [],
      }
      if (!canSendRef.current) {
        if (now.holdSubmit && (browsed !== null || !empty)) {
          hold(asked)
        }
        return
      }
      if (arriving.current > 0) {
        waitsForFiles.current = asked
        sentInWord.current =
          editorRef.current?.editor()?.view.composing ?? false
        setNotice(WAITS_FOR_FILES)
        return
      }
      hold(null)
      pagesLeft.current = 0
      if (browsed !== null) {
        queue?.onEdit(browsed, empty ? null : payload)
        browse(null)
      } else {
        if (empty) return
        beforeSend?.(payload)
        now.submit(payload)
        if (recalled.current) setNotice(null)
        recalled.current = null
      }
      clear()
      hostRef.current.draft.onTextChange('')
      // `remove` would delete the files the message now carries.
      reportFiles([], { reason: browsed === null ? 'submit' : 'edit' })
      flushPlaces(hostRef.current.chat.composerId)
    },
    [browse, clear, editorRef, read, reportFiles, hold],
  )

  // Before the effect that sends: a send that is off must not go out in the
  // same moment the chat can send again.
  const { dropHeld, holdSubmit, heldSends } = send
  const dropped = useRef(dropHeld)
  useEffect(() => {
    const failed = dropped.current !== dropHeld
    dropped.current = dropHeld
    if (!waiting.current?.own) return
    if (!failed && (canSend || holdSubmit)) return
    hold(null)
    hostRef.current.send.onHeldDropped(failed ? 'failed' : 'blocked')
  }, [dropHeld, holdSubmit, canSend, hold])

  // What waited goes once the composer can send and has a model. The person's
  // own goes without one too: the chat says what is missing, as for any Enter.
  // Also when the host only now says what waits (`heldSends`).
  useEffect(() => {
    if (!canSend) return
    const held = waiting.current
    if (held?.own && held.text === textRef.current) {
      submit(undefined, held.skills)
    }
    if (!ready) return
    const { claimDraftSend } = hostRef.current.send
    // Asking uses the claim up, so only now, and also when it is not needed:
    // left over, it would send the next composer's draft.
    const claimed = claimDraftSend()
    // Of a send decided before this composer nobody saw a phrase light up.
    const decided = waiting.current ?? { text: claimed ?? '', skills: [] }
    if (!held?.own && decided.text.trim() && decided.text === textRef.current) {
      submit(undefined, decided.skills)
    }
    for (const text of heldSends.current.splice(0)) {
      hostRef.current.send.submit({ text, attachments: [] })
    }
  }, [canSend, ready, submit, heldSends])

  /** The person changed the draft in the editor. */
  const onEditorChange = useCallback(
    (text: string, ids: string[], places?: DraftPlaces) => {
      textRef.current = text
      setHasText(text.trim() !== '')
      pagesLeft.current = 0
      if (recalled.current && isAnother(text, recalled.current.text)) {
        recalled.current = null
        setNotice(null)
      }
      if (waiting.current?.text !== text) hold(null)
      if (waitsForFiles.current && waitsForFiles.current.text !== text) {
        waitsForFiles.current = sentInWord.current
          ? { ...waitsForFiles.current, text }
          : null
        if (!sentInWord.current) setNotice(null)
      }
      const present = new Set(ids)
      const kept = filesRef.current.filter((file) => present.has(file.id))
      const gone = filesRef.current.filter((file) => !present.has(file.id))
      for (const file of gone) deleted.current.set(file.id, asFresh(file))
      const known = new Set(kept.map((file) => file.id))
      const back = ids.flatMap((id) => {
        const file = known.has(id) ? undefined : deleted.current.get(id)
        deleted.current.delete(id)
        return file ? [file] : []
      })
      // Once for both, as when an undo takes a drawing back: what goes stays
      // stored until what comes back is.
      if (gone.length > 0 || back.length > 0) {
        const reason =
          back.length === 0
            ? 'remove'
            : gone.length === 0
              ? 'attach'
              : 'replace'
        reportFiles([...kept, ...withOwnNames(back, kept)], { reason })
      }
      // After the files: a place counts for one the draft has.
      if (browsedRef.current === null) {
        hostRef.current.draft.onTextChange(text, places)
      }
    },
    [reportFiles, hold],
  )
  // Files whose chip was deleted, for an undo to bring back with their bytes.
  const deleted = useRef(new Map<string, Attachment>())

  // Ids, bytes and thumbnails the host learned since.
  const { syncedAttachments } = draft
  useEffect(() => {
    if (!syncedAttachments) return
    const next = mergeSyncedAttachments(filesRef.current, syncedAttachments)
    if (next !== filesRef.current) show(next)
  }, [syncedAttachments, show])

  /** False when one was too big and stayed out; the notice says so. */
  const attach = useCallback(
    (picked: Attachment[], placement: ChipPlacement = 'caret') => {
      if (picked.length === 0) return true
      const { fit, notice: tooBig } = splitOversized(picked)
      setNotice(tooBig)
      if (fit.length === 0) return false
      // In the list first: a chip the list doesn't know is not drawn.
      addFiles(fit)
      editorRef.current?.insertChips(
        fit.map((file) => file.id),
        placement,
      )
      return tooBig === null
    },
    [addFiles, editorRef],
  )
  /** A quote with another comment, a picture that was drawn on: a new file, or
      the store would keep the old one's bytes. */
  const change = useCallback(
    (id: string, next: Attachment) => {
      const old = filesRef.current.find((file) => file.id === id)
      if (!old) return
      const others = filesRef.current.filter((file) => file.id !== id)
      const [named] = withOwnNames([next], others)
      deleted.current.set(id, asFresh(old))
      reportFiles(
        filesRef.current.map((file) => (file.id === id ? named : file)),
        { reason: 'replace' },
      )
      editorRef.current?.changeChip(id, named.id)
    },
    [editorRef, reportFiles],
  )
  const drawOn = useCallback(
    (id: string) =>
      openDrawing(() => {
        if (!filesRef.current.some((file) => file.id === id)) return
        // A send that waits was for the picture as it was.
        hold(null)
        if (waitsForFiles.current !== null) {
          waitsForFiles.current = null
          setNotice(null)
        }
        setDrawnId(id)
      }, setNotice),
    [hold],
  )
  const finishDrawing = (next: Attachment | null, failure?: string) => {
    setDrawnId(null)
    if (failure) {
      setNotice(failure)
      // A send decided before was for the picture with its marks.
      hostRef.current.send.claimDraftSend()
    }
    if (!next || !drawnId) return
    change(drawnId, next)
    // The caret goes back into the box, but no phone's keyboard opens by itself.
    if (!window.matchMedia?.(TOUCH_FIRST_QUERY).matches)
      editorRef.current?.focus()
  }

  /** Take files in once they are here (`null` = gone). */
  const receive = useCallback(
    async <T>(
      files: Promise<ReadonlyArray<T | null>>,
      take: (found: ReadonlyArray<T | null>) => boolean | void,
    ) => {
      arriving.current += 1
      const found = await files.catch(() => null)
      try {
        // Put into a word an input method is writing, they would double it.
        // The limit is for Android, which can keep a word open while idle.
        await editorRef.current?.waitForComposition(AbortSignal.timeout(10_000))
      } catch {
        // Without the wait the word may break, but the files are not lost.
      }
      sentInWord.current = false
      arriving.current -= 1
      // The files change the draft themselves; only the person's own changes
      // take the send back.
      const sends = waitsForFiles.current
      const whole = take(found ?? []) !== false
      waitsForFiles.current = null
      if (!whole) return
      if (found === null || found.includes(null)) {
        setNotice('A file is gone. Attach it again, or send without it.')
      } else if (sends && arriving.current > 0) {
        waitsForFiles.current = { ...sends, text: textRef.current }
        setNotice(WAITS_FOR_FILES)
      } else if (sends) {
        setNotice(null)
        submitRef.current(undefined, sends.skills)
      }
    },
    [editorRef],
  )
  const submitRef = useRef(submit)
  submitRef.current = submit

  // Read at once, but put in one after the other, in the order they were added.
  const lastAttach = useRef(Promise.resolve())
  const attachFiles = useCallback(
    (picked: File[]): Promise<void> => {
      if (picked.length === 0) return Promise.resolve()
      const read = attachmentsFromFiles(picked).catch(() => [null])
      const inTurn = lastAttach.current.then(
        () => read,
        () => read,
      )
      lastAttach.current = receive<Attachment>(inTurn, (found) =>
        attach(found.filter((file) => file !== null)),
      )
      return lastAttach.current
    },
    [attach, receive],
  )

  // A copied prompt brings its files along (`prompt-clipboard`).
  const onCopy = useCallback(
    (event: ClipboardEvent, chips: SentDraft['chips']) => {
      const at = new Map(chips.map((chip) => [chip.id, chip.offset]))
      const payload = promptClipboardPayload(
        chipsInOrder(
          filesRef.current,
          chips.map((chip) => chip.id),
        ).flatMap((file) => {
          const offset = at.get(file.id)
          return offset === undefined
            ? []
            : [{ ...withoutOffset(file), offset }]
        }),
        hostRef.current.chat.sessionId,
      )
      if (payload && event.clipboardData) {
        writePromptClipboard(event.clipboardData, payload)
      }
    },
    [],
  )
  const pasteAsText = usePasteAsText()
  const onPaste = useCallback(
    (event: ClipboardEvent): boolean => {
      const asText = pasteAsText()
      const payload = readPromptClipboard(event.clipboardData)
      const editor = editorRef.current
      if (!editor) return false
      const state = editor.editor()?.state
      const inCode = state !== undefined && isInCodeBlock(state)
      if (!payload) {
        if (asText || inCode || !event.clipboardData) return false
        // Where nothing can be attached, a long text stays text.
        if (hostRef.current.chat.capabilities?.attachments === false) {
          return false
        }
        const file = longPaste(
          pastedText(event.clipboardData),
          filesRef.current,
        )
        if (!file) return false
        if (attach([file])) setNotice(LONG_PASTE_NOTICE)
        return true
      }
      const words = promptWords(event.clipboardData, payload)
      if (!words || inCode || !hasPromptOffsets(payload)) {
        // Into an empty draft the chips lead, as above the message they are from.
        const blank =
          textRef.current.trim() === '' && filesRef.current.length === 0
        void receive(promptClipboardEntries(payload), (found) =>
          attach(
            found.filter((file) => file !== null),
            blank ? 'start' : 'caret',
          ),
        )
        // Chips alone carry no words; else the words paste as any text. The
        // clipboard's own text would bring the quotes a second time.
        if (payload.text === undefined) return !words
        editor.insertText(words)
        return true
      }
      const ids = payload.attachments.map(() => uid())
      editor.insertText(
        words,
        payload.attachments.map(({ offset }, i) => ({ id: ids[i], offset })),
      )
      // The chips show once their files are back.
      void receive(promptClipboardEntries(payload), (found) => {
        editor.removeChips(new Set(ids.filter((_, i) => !found[i])))
        // Only into the draft they were pasted in: by now it can be sent, or
        // another one be open. A chip deleted meanwhile keeps its file for an
        // undo.
        const present = new Set(editor.read().chips.map((chip) => chip.id))
        const back: Attachment[] = []
        found.forEach((file, i) => {
          if (!file) return
          const pasted = { ...file, id: ids[i] }
          if (present.has(pasted.id)) back.push(pasted)
          else deleted.current.set(pasted.id, pasted)
        })
        if (back.length > 0) {
          addFiles(back)
          // The words came before the files and said nothing of their places.
          if (browsedRef.current === null && !gone.current) {
            hostRef.current.draft.onTextChange(textRef.current, editor.places())
          }
        }
      })
      return true
    },
    [addFiles, attach, editorRef, pasteAsText, receive],
  )

  /** Back to an empty draft of the person's own. */
  const drop = useCallback(() => {
    browse(null)
    show([])
    clear()
    // What was to go out with the files is gone; they must not go alone.
    waitsForFiles.current = null
    flushPlaces(hostRef.current.chat.composerId)
  }, [browse, clear, show])

  const load = useCallback(
    (result: HistoryNavResult): boolean => {
      // Files on their way belong to the draft they were pasted in.
      if (result.kind === 'noop' || arriving.current > 0) return false
      const { target } = result
      const previous = browsedRef.current
      if (previous !== null && previous !== target.id) {
        hostRef.current.queue?.onRelease(previous)
      }
      recalled.current = null
      pagesLeft.current = 0
      browse(target.id)
      const count = browseCount.current
      show(target.attachments.map(withoutOffset))
      textRef.current = target.text
      setHasText(target.text.trim() !== '')
      const sentWith = target.id === null ? undefined : (target.skills ?? [])
      editorRef.current?.load(target.text, target.attachments, sentWith)
      if (target.id === null) flushPlaces(hostRef.current.chat.composerId)
      if (target.id !== null) {
        void hostRef.current.queue?.onReserve(target.id).then((reserved) => {
          if (reserved || browseCount.current !== count) return
          // It already went to the agent: a copy would send it twice.
          drop()
        })
      }
      return true
    },
    [browse, drop, editorRef, show],
  )
  const queued = host.queue?.messages
  useEffect(() => {
    const id = browsedRef.current
    if (id !== null && !queued?.some((message) => message.id === id)) drop()
  }, [queued, drop])

  const recall = useCallback(
    (direction: 'up' | 'down'): boolean => {
      const { sent, draft: own } = hostRef.current
      const editor = editorRef.current
      // Files here, or on their way, make it a draft of the person's own.
      if (!sent || filesRef.current.length > 0 || arriving.current > 0) {
        return false
      }
      const at =
        recalled.current?.text === textRef.current ? recalled.current : null
      if (at ? !editor?.isAtEdge(direction) : textRef.current !== '') {
        return false
      }
      const next = stepPrompt(sent.prompts(), at, direction)
      if (next === undefined) {
        if (direction === 'down' || !sent.loadEarlier) return false
        pagesLeft.current = MAX_PAGES
        sent.loadEarlier()
        return true
      }
      recalled.current = next
      hold(null)
      pagesLeft.current = 0
      const text = next?.text ?? ''
      textRef.current = text
      setHasText(text !== '')
      editor?.replace(text)
      own.onTextChange(text)
      setNotice(next ? leftBehind(next) : null)
      return true
    },
    [editorRef, hold],
  )

  const history = useCallback(
    (direction: 'up' | 'down') => {
      const { queue, sent } = hostRef.current
      const queued = queue?.messages ?? []
      if (recalled.current?.text === textRef.current) return recall(direction)
      // What waits comes first: it is taken out of the queue, and one that
      // was sent is only copied, so one key must not mix them.
      if (queued.length > 0 || browsedRef.current !== null) {
        return load(
          nextHistoryTarget(
            queued,
            browsedRef.current,
            textRef.current,
            direction,
            filesRef.current,
            editorRef.current?.choseSkills(),
          ),
        )
      }
      return sent?.waits ? false : recall(direction)
    },
    [editorRef, load, recall],
  )

  // The page that ↑ asked for is here. Whatever the person does meanwhile
  // takes the wish back.
  const loadingEarlier = host.sent?.loadingEarlier
  useEffect(() => {
    if (loadingEarlier || pagesLeft.current === 0) return
    const { sent } = hostRef.current
    const left = pagesLeft.current - 1
    pagesLeft.current = 0
    if (!sent || sent.earlierFailed || !editorRef.current?.hasFocus()) return
    history('up')
    // An agent's long turn can fill a page alone.
    if (pagesLeft.current > 0) pagesLeft.current = left
  }, [loadingEarlier, editorRef, history])

  // The queue's Edit. A request already here on mount was answered before.
  const { editQueuedRequest } = host
  const answered = useRef(editQueuedRequest?.nonce)
  useEffect(() => {
    if (!editQueuedRequest || answered.current === editQueuedRequest.nonce) {
      return
    }
    answered.current = editQueuedRequest.nonce
    const request = editQueuedRequest
    // After this commit: the editor draws the message's chips at once.
    queueMicrotask(() => {
      load(
        queuedTargetFor(
          hostRef.current.queue?.messages ?? [],
          browsedRef.current,
          textRef.current,
          request.id,
          filesRef.current,
          editorRef.current?.choseSkills(),
        ),
      )
      editorRef.current?.focus()
    })
  }, [editQueuedRequest, editorRef, load])

  // Going away mid-edit: this is the only copy, so the host keeps it.
  useEffect(
    () => () => {
      const id = browsedRef.current
      if (id === null) return
      hostRef.current.queue?.onAbandon(id, {
        text: textRef.current.trim(),
        attachments: filesRef.current,
      })
      // A file that comes later joins the draft, alone.
      browsedRef.current = null
      filesRef.current = []
    },
    [],
  )

  // Mounted, but in a tab behind another: `inert` keeps it out of reach.
  const isHidden = useCallback(
    () => Boolean(shellRef.current?.closest('[inert]')),
    [shellRef],
  )
  // The insert bus: IDE, browser, voice, question cards and worker pages.
  const { composerId, externalInput, sessionId } = chat
  // Dictation goes where the caret was (`lib/composer-place`). A side chat has
  // a mic as well, so it keeps places too, though no page may write into it.
  // An answer box keeps none and is no chat's: what is dictated meanwhile is
  // for the message, which is stored.
  const answering = send.answerActions !== undefined
  useEffect(
    () =>
      registerPlaceKeeper(composerId, {
        chatId: answering ? undefined : sessionId,
        element: () => editorRef.current?.editor()?.view.dom ?? null,
        hold: () =>
          answering ? null : (editorRef.current?.holdPlace() ?? null),
        holdAt: (place) => editorRef.current?.holdPlace(place) ?? null,
        text: () => editorRef.current?.text() ?? null,
        subject: () => browsedRef.current,
        focus: () => editorRef.current?.focus(),
      }),
    [answering, composerId, editorRef, sessionId],
  )
  useEffect(() => {
    if (!externalInput) return
    // A page hands a longer text over line by line. Written as one, its blank
    // lines and code blocks stay what they are.
    let lines: string[] = []
    let stay = true
    const write = () => {
      if (lines.length === 0) return
      editorRef.current?.append(lines.join('\n'), false, stay)
      if (!stay) editorRef.current?.focus()
      lines = []
      stay = true
    }
    const off = [
      registerComposer(composerId, sessionId, isHidden),
      onComposerAttach((picked) => void attachFiles(picked), composerId),
      onComposerFocusRequest(
        ({ atEnd }) => editorRef.current?.focus(atEnd),
        composerId,
      ),
      onComposerInsert(({ text, inline, submit: sends, focus }) => {
        if (!sends) {
          if (inline) {
            write()
            editorRef.current?.append(text, true)
            if (focus !== false) editorRef.current?.focus()
            return
          }
          if (lines.length === 0) queueMicrotask(write)
          lines.push(text)
          if (focus !== false) stay = false
          return
        }
        write()
        // An answer goes out on its own, past the editor: it is nobody's
        // draft. Until the chat can send, it waits where the person sees it
        // if nothing is written there, else beside what is. The send lock
        // holds what is in the editor, and an answer is not locked.
        const { send: now, draft: seed } = hostRef.current
        if (readyRef.current) {
          now.submit({ text, attachments: [] })
        } else if (
          sendLockedRef.current ||
          browsedRef.current !== null ||
          textRef.current.trim() !== '' ||
          filesRef.current.length > 0
        ) {
          now.heldSends.current.push(text)
        } else {
          editorRef.current?.load(text)
          textRef.current = text
          setHasText(true)
          seed.onTextChange(text)
          hold({ text, own: false, skills: [] })
        }
      }, composerId),
    ]
    return () => {
      write()
      for (const stop of off) stop()
    }
  }, [
    attachFiles,
    composerId,
    editorRef,
    externalInput,
    isHidden,
    sessionId,
    hold,
  ])
  // Files dropped on the chat's row in the list, before the chat was open. Not
  // for one nobody sees: the chat is opening somewhere else for them.
  useEffect(() => {
    if (externalInput && sessionId && !isHidden())
      void attachFiles(claimHeldFiles(sessionId))
  }, [attachFiles, externalInput, isHidden, sessionId])

  const stash = useCallback(async () => {
    if (browsedRef.current !== null) {
      setNotice(
        "A message from the queue can't be stashed. Take it out of the queue first.",
      )
      return
    }
    if (arriving.current > 0) {
      setNotice('This can be stashed as soon as its files are here.')
      return
    }
    const inner = editorRef.current?.editor()
    const words = textRef.current
    const ids = filesRef.current.map(({ id }) => id).join()
    const { text, attachments } = read()
    if (!text && attachments.length === 0) return
    try {
      await stashPrompt(
        text,
        // The bytes come along: the chat's own copies go with its draft.
        await Promise.all(
          attachments.map((file) =>
            stashedFile(file, hostRef.current.chat.sessionId),
          ),
        ),
      )
    } catch (err) {
      setNotice(`Not stashed: ${errText(err)}`)
      return
    }
    // Written on meanwhile, here or, with this composer gone, anywhere: then it
    // is in both, never in neither.
    const same =
      Boolean(inner) &&
      editorRef.current?.editor() === inner &&
      textRef.current === words &&
      filesRef.current.map(({ id }) => id).join() === ids
    if (!same) return
    recalled.current = null
    hold(null)
    setNotice(null)
    clear()
    hostRef.current.draft.onTextChange('')
    reportFiles([], { reason: 'remove' })
  }, [editorRef, clear, read, reportFiles, hold])

  const unstash = useCallback(
    async ({ id, text, files: stashed }: StashedPrompt) => {
      const back = await Promise.all(
        stashed.map(async ({ name, type, data, offset }) => {
          const file = new File([data], name, { type })
          const [attachment] = await attachmentsFromFiles([file])
          return { ...attachment, offset }
        }),
      )
      const editor = editorRef.current
      const inner = editor?.editor()
      if (!editor || !inner) return false
      // An answer took the box: the prompt stays in the stash.
      if (hostRef.current.send.answerActions !== undefined) return false
      if (browsedRef.current !== null) {
        setNotice('First finish the message from the queue that is in the box.')
        return false
      }
      // In the list first: a chip the list doesn't know is not drawn.
      addFiles(back.map(withoutOffset))
      if (text) {
        editor.append(
          text,
          false,
          false,
          back.map(({ id, offset }) => ({ id, offset })),
        )
      } else {
        editor.insertChips(
          back.map(({ id }) => id),
          'end',
        )
      }
      // A command at its end opens no menu, which would take the next Enter.
      tellDraftLoaded(inner)
      // Only now, and the words once more: what was saved while they went in
      // was not all of them.
      const { chat, draft } = hostRef.current
      keepUntilSaved(chat.sessionId ?? chat.composerId, id)
      draft.onTextChange(textRef.current, editor.places())
      editor.focus()
      return true
    },
    [addFiles, editorRef],
  )

  return {
    stash,
    unstash,
    say: setNotice,
    files,
    hasContent: hasText || files.length > 0,
    hasText,
    blocked,
    canSend,
    waits,
    notice,
    dismissNotice: () => setNotice(null),
    submit,
    attach,
    attachFiles,
    change,
    drawn,
    drawOn,
    finishDrawing,
    history,
    onEditorChange,
    onPaste,
    onCopy,
  }
}
