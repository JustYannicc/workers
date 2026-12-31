import {
  type RefObject,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { uid } from '@/hooks/use-conversations'
import { copyOf, sameBytes } from '@/lib/attachments/copies'
import {
  type DraftAttachmentChange,
  mergeSyncedAttachments,
  restoredDraftAttachment,
} from '@/lib/attachments/draft-attachments'
import {
  attachmentsFromFiles,
  foldersNotice,
  splitOversized,
} from '@/lib/attachments/from-files'
import { withOwnNames } from '@/lib/attachments/names'
import { photoNotice } from '@/lib/attachments/photo-notice'
import { chipsInOrder } from '@/lib/attachments/placement'
import {
  fileFor,
  hasPromptOffsets,
  promptClipboardEntries,
  promptClipboardPayload,
  readPromptClipboard,
  writePromptClipboard,
} from '@/lib/attachments/prompt-clipboard'
import { beginChatSend } from '@/lib/chat-sends'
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
import {
  type ComposerDraft,
  draftToReturn,
  type HistoryNavResult,
  nextHistoryTarget,
  queuedTargetFor,
} from '../../queue-history'
import type {
  ComposerHost,
  ComposerSubmitPayload,
  SendWay,
  SentPrompt,
} from '../host'
import { isInCodeBlock } from './code-position'
import type { DraftEditorHandle } from './DraftEditor'
import { type ChipPlacement, type SentDraft, tellDraftLoaded } from './draft'
import { filesLeftBehind, stepPrompt } from './prompt-history'

/** Pages that one ↑ looks through for a message of the person's. */
const MAX_PAGES = 8

/** Whether nothing of the message `was` is left at either end of `text`. */
function isAnother(text: string, was: string): boolean {
  return !text.includes(was.slice(0, 12)) && !text.includes(was.slice(-12))
}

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

function withoutOffset({ offset, ...attachment }: Attachment): Attachment {
  void offset
  return attachment
}

const WAITS_FOR_FILES = 'This goes out as soon as its files are here.'
const STASH_WAITS_FOR_FILES =
  'This can be stashed as soon as the pasted files are here.'

/** A send that waits: what was written then, and the skills that were lit. */
interface HeldSend {
  text: string
  skills: readonly string[]
  /** The person's Enter; false for an insert that asked to be sent. */
  own: boolean
  /** The folder it was sent in; none was known while the chat still loaded. */
  folder: string | null
  way?: SendWay
  waitsForModel?: boolean
}

/**
 * Everything about the draft but its looks: the files in it, the queued
 * message being edited, and when a send goes. The rules are the host's
 * (`composer/host`), and each protects something a person wrote.
 */
export function useDraftState(
  host: ComposerHost,
  editorRef: RefObject<DraftEditorHandle | null>,
  shellRef: RefObject<HTMLDivElement | null>,
  /** The send lock is closed: nothing written here goes out. */
  sendLocked: boolean,
  /** True keeps every send back, also one that goes later by itself. */
  holdsSend: () => boolean,
) {
  const { chat, draft, send } = host
  const sendLockedRef = useRef(sendLocked)
  sendLockedRef.current = sendLocked
  // Handlers outlive the render that made them; they read the host here.
  const hostRef = useRef(host)
  const holdsSendRef = useRef(holdsSend)
  useLayoutEffect(() => {
    hostRef.current = host
    holdsSendRef.current = holdsSend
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

  // The draft a send waits for: an Enter while the chat still loads, or an
  // answer with nowhere to go yet. Once it changes, it is the person's again.
  const waiting = useRef<HeldSend | null>(null)
  // The person's own send that waits, for the button to show it.
  const [pending, setPending] = useState<HeldSend | null>(null)
  const setWaiting = useCallback((next: HeldSend | null) => {
    waiting.current = next
    setPending(next)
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
      setWaiting(null)
      hostRef.current.onBrowseQueued(id)
    },
    [setWaiting],
  )

  /** A queued message being edited is not the draft, but the host keeps it too. */
  const reportEdit = useCallback(() => {
    const id = browsedRef.current
    if (id === null) return
    hostRef.current.queue?.onChange?.(id, {
      text: textRef.current,
      attachments: filesRef.current,
    })
  }, [])

  const reportFiles = useCallback(
    (next: Attachment[], change: DraftAttachmentChange) => {
      show(next)
      setWaiting(null)
      if (browsedRef.current === null) {
        hostRef.current.draft.onAttachmentsChange(next, change)
      } else {
        reportEdit()
      }
    },
    [reportEdit, setWaiting, show],
  )

  const blocked = chat.blocked || (send.streaming && !send.queueWhileStreaming)
  const canSend = !blocked && !send.submitBlocked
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
  // Closing the send lock takes back a send that waits, also one that was
  // decided before the chat opened.
  useEffect(() => {
    if (!sendLocked) return
    setWaiting(null)
    hostRef.current.send.claimDraftSend()
    if (waitsForFiles.current === null) return
    waitsForFiles.current = null
    setNotice(null)
  }, [sendLocked, setWaiting])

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
      // The first place of a chip that stands twice.
      const places = new Map(
        [...(sent?.chips ?? [])].reverse().map((c) => [c.id, c.offset]),
      )
      const skills = (editorRef.current?.skills() ?? []).filter(
        (id) => !held || held.includes(id),
      )
      return {
        text,
        ...(skills.length > 0 ? { skills } : {}),
        attachments: chipsInOrder(
          filesRef.current,
          (sent?.chips ?? []).map(({ id }) => id),
        ).map((file) => {
          const at = places.get(file.id)
          return at === undefined || text === ''
            ? file
            : { ...file, offset: Math.min(Math.max(at - lead, 0), text.length) }
        }),
      }
    },
    [editorRef],
  )

  // The draft that was in the editor when a queued message was opened. The
  // host keeps it too: nothing is reported while a queued message is here.
  const aside = useRef<ComposerDraft | null>(null)
  /** A queued message has left the editor: back to the draft, which is not
   *  reported as emptied, or a blank one. */
  const returnToDraft = useCallback(() => {
    const { text, attachments } = draftToReturn(
      aside.current,
      hostRef.current.draft.stored?.(),
    )
    aside.current = null
    browse(null)
    show(attachments.map(withoutOffset))
    textRef.current = text
    setHasText(text.trim() !== '')
    // What was to go out with the files is gone; they must not go alone.
    waitsForFiles.current = null
    const open = () => {
      editorRef.current?.load(text, attachments)
      flushPlaces(hostRef.current.chat.composerId)
    }
    // After this commit: the editor draws the files' chips at once.
    if (attachments.length > 0) queueMicrotask(open)
    else open()
  }, [browse, editorRef, show])

  const submit = useCallback(
    (
      beforeSend?: (payload: ComposerSubmitPayload) => void,
      held?: readonly string[],
      way?: SendWay,
      modelTimedOut = false,
    ) => {
      if (sendLockedRef.current) return
      if (holdsSendRef.current()) {
        // The person sends again once it is decided, never the draft by itself.
        setWaiting(null)
        waitsForFiles.current = null
        return
      }
      const { send: now, queue } = hostRef.current
      const payload = read(held)
      const asked = {
        text: textRef.current,
        skills: payload.skills ?? [],
        own: true,
        folder: hostRef.current.files.folder.value,
        way,
      }
      const empty = payload.text === '' && payload.attachments.length === 0
      const browsed = browsedRef.current
      if (way === 'new' && browsed !== null) return
      const { selected, loading } = hostRef.current.models
      const waitsForModel =
        !modelTimedOut &&
        browsed === null &&
        payload.text !== '' &&
        selected === null &&
        loading === true
      const emptyBox = () => {
        if (recalled.current) setNotice(null)
        recalled.current = null
        clear()
        hostRef.current.draft.onTextChange('')
        // `remove` would delete the files the message now carries.
        reportFiles([], { reason: 'submit' })
        flushPlaces(hostRef.current.chat.composerId)
      }
      if (!canSendRef.current || waitsForModel) {
        if (
          now.holdSubmit &&
          !blocked &&
          !waitsForModel &&
          (!way || way === 'here') &&
          browsed === null &&
          arriving.current === 0 &&
          payload.attachments.length === 0
        ) {
          const local = now.whilePreparing?.(payload.text)
          if (local) {
            setWaiting(null)
            if (local === 'consumed') {
              pagesLeft.current = 0
              emptyBox()
            }
            return
          }
        }
        if (
          (now.holdSubmit || canSendRef.current) &&
          (browsed !== null || !empty)
        ) {
          setWaiting({ ...asked, waitsForModel })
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
      setWaiting(null)
      pagesLeft.current = 0
      if (browsed !== null) {
        queue?.onEdit(browsed, empty ? null : payload)
        returnToDraft()
        return
      }
      if (empty) return
      beforeSend?.(payload)
      // The box is emptied below, so it goes out one way or the other.
      if ((way === 'new' || way === 'next') && now.submitInBackground) {
        now.submitInBackground(payload, way)
      } else {
        now.submit(
          way === 'opposite' ? { ...payload, opposite: true } : payload,
        )
      }
      emptyBox()
    },
    [blocked, clear, editorRef, read, reportFiles, returnToDraft, setWaiting],
  )

  // Before the effects that send: a send that is off must not go out in the
  // same moment the chat can send again.
  const { dropHeld, holdSubmit, onHeldDropped } = send
  const dropped = useRef(dropHeld)
  useEffect(() => {
    const failed = dropped.current !== dropHeld
    dropped.current = dropHeld
    if (!waiting.current?.own) return
    if (!failed && (canSend || holdSubmit)) return
    setWaiting(null)
    onHeldDropped?.(failed ? 'failed' : 'blocked')
  }, [dropHeld, canSend, holdSubmit, onHeldDropped, setWaiting])
  // The same without a word: its folder is another one or gone, or the person
  // pressed Stop.
  const { dropHeldSubmit } = send
  const folder = host.files.folder.value
  const droppedSubmit = useRef(dropHeldSubmit)
  useEffect(() => {
    const from = waiting.current?.folder ?? null
    const moved = from !== null && from !== folder
    if (!moved && droppedSubmit.current === dropHeldSubmit) return
    droppedSubmit.current = dropHeldSubmit
    setWaiting(null)
  }, [dropHeldSubmit, folder, setWaiting])
  // A send that waits is off when another box takes this one's place: the
  // draft is that one's then. Of an edited message of the queue `onAbandon`
  // says it.
  useLayoutEffect(
    () => () => {
      if (waiting.current?.own && browsedRef.current === null) {
        hostRef.current.send.onHeldDropped?.('replaced')
      }
      // Going to another workspace takes a held Enter back: the draft may be
      // sent or changed there, and nobody would see this one go.
      setWaiting(null)
    },
    [setWaiting],
  )

  // Learning the harness is fine. Picking another one changes the models.
  const knownHarness = useRef(chat.harness)
  useEffect(() => {
    if (!chat.harness) return
    const previous = knownHarness.current
    knownHarness.current = chat.harness
    if (
      previous &&
      previous !== chat.harness &&
      waiting.current?.waitsForModel
    ) {
      setWaiting(null)
    }
  }, [chat.harness, setWaiting])

  // The chat takes its model just after the list arrives. If neither comes,
  // let the chat explain what is missing, as for a manual send.
  const { loading } = host.models
  useEffect(() => {
    if (!canSend || ready || !pending?.waitsForModel) return
    const timer = setTimeout(
      () => {
        if (waiting.current === pending) {
          submit(undefined, pending.skills, pending.way, true)
        }
      },
      loading ? 15_000 : 1_000,
    )
    return () => clearTimeout(timer)
  }, [canSend, ready, pending, loading, submit])

  // Without a model the person's own goes too: the chat says what is missing,
  // as for any Enter then.
  useEffect(() => {
    if (!canSend || ready) return
    const own = waiting.current
    if (own?.own && !own.waitsForModel) submit(undefined, own.skills, own.way)
  }, [canSend, ready, submit])
  // What waited goes once the composer can send and has a model, also when
  // the host only now says what waits.
  const { heldSends } = send
  useEffect(() => {
    if (!ready) return
    const { claimDraftSend } = hostRef.current.send
    // Asking uses the claim up, so only now, and also when it is not needed:
    // left over, it would send the next composer's draft.
    const claimed = claimDraftSend()
    // Of a send decided before this composer nobody saw a phrase light up.
    const held = waiting.current
    const decided = held ?? { text: claimed ?? '', skills: [] }
    // The person's own can be files alone, or a queued message emptied.
    if (
      held?.own ||
      (decided.text.trim() && decided.text === textRef.current)
    ) {
      submit(undefined, decided.skills, held?.way)
    }
    for (const { text, settled } of heldSends.current.splice(0)) {
      hostRef.current.send.submit({ text, attachments: [] })
      settled()
    }
  }, [ready, submit, heldSends])

  /** The person changed the draft in the editor. */
  const onEditorChange = useCallback(
    (text: string, ids: string[]) => {
      textRef.current = text
      setHasText(text.trim() !== '')
      pagesLeft.current = 0
      if (recalled.current && isAnother(text, recalled.current.text)) {
        recalled.current = null
        setNotice(null)
      }
      if (waiting.current?.text !== text) setWaiting(null)
      if (waitsForFiles.current && waitsForFiles.current.text !== text) {
        waitsForFiles.current = sentInWord.current
          ? { ...waitsForFiles.current, text }
          : null
        if (!sentInWord.current) setNotice(null)
      }
      if (browsedRef.current === null) {
        hostRef.current.draft.onTextChange(text)
      } else {
        reportEdit()
      }
      const present = new Set(ids)
      const kept = filesRef.current.filter((file) => present.has(file.id))
      const gone = filesRef.current.filter((file) => !present.has(file.id))
      for (const file of gone) deleted.current.set(file.id, file)
      if (gone.length > 0) reportFiles(kept, { reason: 'remove' })
      const known = new Set(kept.map((file) => file.id))
      const back = ids.flatMap((id) => {
        const file = known.has(id) ? undefined : deleted.current.get(id)
        deleted.current.delete(id)
        return file ? [file] : []
      })
      if (back.length > 0) {
        // A queued message's files are not released: they keep their copies.
        const files =
          browsedRef.current === null ? back.map(restoredDraftAttachment) : back
        reportFiles([...kept, ...withOwnNames(files, kept)], {
          reason: 'attach',
        })
      }
    },
    [reportEdit, reportFiles, setWaiting],
  )
  // Files whose chip was deleted, for an undo to bring back with their bytes.
  const deleted = useRef(new Map<string, Attachment>())

  // The places are used up; saved with the draft they would soon be wrong.
  useEffect(() => {
    const { initialAttachments, onAttachmentsChange } = hostRef.current.draft
    if (initialAttachments?.some((file) => file.offset !== undefined)) {
      onAttachmentsChange(filesRef.current, { reason: 'hydrate' })
    }
  }, [])

  // Ids, bytes and thumbnails the host learned since.
  const { syncedAttachments } = draft
  useEffect(() => {
    if (!syncedAttachments) return
    const next = mergeSyncedAttachments(filesRef.current, syncedAttachments)
    if (next !== filesRef.current) show(next)
  }, [syncedAttachments, show])

  const attachCount = useRef(0)
  /** False when one was too big and stayed out; the notice says so. */
  const attach = useCallback(
    (picked: Attachment[], placement: ChipPlacement = 'caret') => {
      if (picked.length === 0) return true
      const { fit, notice: tooBig } = splitOversized(picked)
      setNotice(tooBig)
      if (fit.length === 0) return false
      // A newer copy of a file that is in the draft takes the older one's
      // place, and its name. An undo brings the older one back.
      const held = filesRef.current
      const older = fit.map(({ source }) => copyOf(source, held))
      const named = withOwnNames(
        fit,
        held.filter((file) => !older.includes(file)),
      )
      const newer = new Map<string, Attachment>()
      const added = named.filter((file, i) => {
        const before = older[i]
        if (before) {
          newer.set(before.id, file)
          deleted.current.set(before.id, before)
        }
        return !before
      })
      // In the list first: a chip the list doesn't know is not drawn.
      if (newer.size > 0) {
        // The older one goes first: while its stored copy is there, the worker
        // would give the newer one another name.
        reportFiles(
          held.filter((file) => !newer.has(file.id)),
          { reason: 'remove' },
        )
        reportFiles(
          held.map((file) => newer.get(file.id) ?? file),
          { reason: 'attach' },
        )
        editorRef.current?.replaceChips(
          new Map([...newer].map(([id, file]) => [id, file.id])),
        )
      }
      if (added.length > 0) {
        reportFiles([...filesRef.current, ...added], { reason: 'attach' })
        editorRef.current?.insertChips(
          added.map((file) => file.id),
          placement,
        )
      }
      // A photo the browser can't convert stays attached (the agent can still
      // open the file), but the person hears before sending.
      const count = ++attachCount.current
      void photoNotice(fit).then((photos) => {
        const still = filesRef.current.some(({ id }) =>
          fit.some((attached) => attached.id === id),
        )
        if (!photos || !still || count !== attachCount.current) return
        setNotice((said) => (said ? `${said} ${photos}` : photos))
      })
      return tooBig === null
    },
    [editorRef, reportFiles],
  )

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
        submitRef.current(undefined, sends.skills, sends.way)
      } else if (arriving.current === 0) {
        setNotice((now) => (now === STASH_WAITS_FOR_FILES ? null : now))
      }
    },
    [editorRef],
  )
  const submitRef = useRef(submit)
  submitRef.current = submit

  // Read at once, but put in one after the other, in the order they were added.
  const lastAttach = useRef(Promise.resolve())
  const attachFiles = useCallback(
    (
      picked: File[],
      folders: readonly string[] = [],
      sources?: readonly string[],
    ): Promise<void> => {
      const left = foldersNotice(folders)
      if (picked.length === 0) {
        if (left === null) return Promise.resolve()
        // In turn as well, or the files before it would take its notice away.
        const say = () => setNotice(left)
        lastAttach.current = lastAttach.current.then(say, say)
        return lastAttach.current
      }
      const read = attachmentsFromFiles(picked).catch(() => [null])
      const fresh = async () => {
        const found = await read
        if (!sources) return found
        const kept: (Attachment | null)[] = []
        for (const [i, file] of found.entries()) {
          const source = sources[i]
          // Twice in one go: the last one counts.
          if (source && sources.lastIndexOf(source, found.length - 1) !== i)
            continue
          const older = copyOf(source, filesRef.current)
          // The very same once more: it is there already.
          if (file && (await sameBytes(older?.file, file.file))) continue
          kept.push(file && source ? { ...file, source } : file)
        }
        return kept
      }
      const inTurn = lastAttach.current.then(fresh, fresh)
      lastAttach.current = receive<Attachment>(inTurn, (found) => {
        const whole = attach(found.filter((file) => file !== null))
        if (left === null) return whole
        // Behind what the attach says about files that are too big.
        setNotice((said) => (whole || said === null ? left : `${said} ${left}`))
        return false
      })
      return lastAttach.current
    },
    [attach, receive],
  )

  // A copied prompt brings its files along (`prompt-clipboard`).
  const onCopy = useCallback(
    (event: ClipboardEvent, chips: SentDraft['chips']) => {
      const at = new Map(chips.map((chip) => [chip.id, chip.offset]))
      const payload = promptClipboardPayload(
        filesRef.current.flatMap((file) => {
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
  const onPaste = useCallback(
    (event: ClipboardEvent): boolean => {
      const payload = readPromptClipboard(event.clipboardData)
      const editor = editorRef.current
      if (!payload || !editor) return false
      const words = event.clipboardData?.getData('text/plain') ?? ''
      const state = editor.editor()?.state
      const inCode = state !== undefined && isInCodeBlock(state)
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
        // Chips alone carry no words; else the words paste as any text.
        return !words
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
          const here = filesRef.current
          reportFiles([...here, ...withOwnNames(back, here)], {
            reason: 'attach',
          })
        }
      })
      return true
    },
    [attach, editorRef, receive, reportFiles],
  )

  const load = useCallback(
    // `changed`: not as the queue has it, but an edit opened again.
    (result: HistoryNavResult, changed = false): boolean => {
      // Files on their way belong to the draft they were pasted in.
      if (result.kind === 'noop' || arriving.current > 0) return false
      const { target } = result
      const previous = browsedRef.current
      if (previous !== null && previous !== target.id) {
        hostRef.current.queue?.onRelease(previous)
      }
      // Its notice was about the message in the box.
      if (recalled.current) setNotice(null)
      recalled.current = null
      pagesLeft.current = 0
      if (target.id === null) {
        returnToDraft()
        return true
      }
      if (previous === null) {
        aside.current = {
          text: textRef.current,
          attachments: read().attachments,
        }
      }
      browse(target.id)
      const count = browseCount.current
      show(target.attachments.map(withoutOffset))
      textRef.current = target.text
      setHasText(target.text.trim() !== '')
      editorRef.current?.load(
        target.text,
        target.attachments,
        target.skills ?? [],
      )
      const id = target.id
      void hostRef.current.queue?.onReserve(id).then((reserved) => {
        if (reserved || browseCount.current !== count) return
        // It already went to the agent: a copy would send it twice. What was
        // typed until the answer came is kept.
        const typed = read()
        if (changed || typed.text !== target.text.trim()) {
          hostRef.current.queue?.onAbandon(
            id,
            typed,
            ...(changed ? ([false, true] as const) : []),
          )
        }
        returnToDraft()
      })
      return true
    },
    [browse, editorRef, read, returnToDraft, show],
  )
  const queued = host.queue?.messages
  useEffect(() => {
    const id = browsedRef.current
    if (id !== null && !queued?.some((message) => message.id === id)) {
      // Delivered, or taken out elsewhere: what was changed in it is kept.
      hostRef.current.queue?.onAbandon(id, read(), true)
      returnToDraft()
    }
  }, [queued, read, returnToDraft])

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
      setWaiting(null)
      pagesLeft.current = 0
      const text = next?.text ?? ''
      textRef.current = text
      setHasText(text !== '')
      editor?.replace(text)
      own.onTextChange(text)
      setNotice(next ? filesLeftBehind(next.files) : null)
      return true
    },
    [editorRef, setWaiting],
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
      const found = queuedTargetFor(
        hostRef.current.queue?.messages ?? [],
        browsedRef.current,
        textRef.current,
        request.id,
        filesRef.current,
        editorRef.current?.choseSkills(),
      )
      const { edit } = request
      if (edit && found.kind === 'load') {
        load({ kind: 'load', target: { ...found.target, ...edit } }, true)
      } else {
        load(found)
      }
      editorRef.current?.focus()
    })
  }, [editQueuedRequest, editorRef, load])

  // The queue's Cancel: the message goes back as it was.
  const { cancelEditRequest } = host
  const cancelled = useRef(cancelEditRequest)
  useEffect(() => {
    if (cancelled.current === cancelEditRequest) return
    cancelled.current = cancelEditRequest
    const id = browsedRef.current
    if (id === null) return
    hostRef.current.queue?.onRelease(id)
    returnToDraft()
    editorRef.current?.focus()
  }, [cancelEditRequest, editorRef, returnToDraft])

  // Going away mid-edit: this is the only copy, so the host keeps it.
  useEffect(
    () => () => {
      const id = browsedRef.current
      if (id === null) return
      hostRef.current.queue?.onAbandon(id, {
        text: textRef.current.trim(),
        attachments: filesRef.current,
      })
    },
    [],
  )

  // The insert bus: IDE, browser, voice, question cards and worker pages.
  const { composerId, externalInput, sessionId } = chat
  // Dictation goes where the caret was (`lib/composer-place`). A side chat has
  // a mic as well, so it keeps places too, though no page may write into it.
  useEffect(
    () =>
      registerPlaceKeeper(composerId, {
        chatId: sessionId,
        element: () => editorRef.current?.editor()?.view.dom ?? null,
        hold: () => editorRef.current?.holdPlace() ?? null,
        holdAt: (place) => editorRef.current?.holdPlace(place) ?? null,
        text: () => editorRef.current?.text() ?? null,
        subject: () => browsedRef.current,
        focus: () => editorRef.current?.focus(),
      }),
    [composerId, editorRef, sessionId],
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
    const hidden = () => Boolean(shellRef.current?.closest('[inert]'))
    if (sessionId && !hidden()) void attachFiles(claimHeldFiles(sessionId))
    const off = [
      registerComposer(composerId, sessionId, hidden),
      onComposerAttach(
        (picked, sources) => void attachFiles(picked, undefined, sources),
        composerId,
      ),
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
          now.heldSends.current.push({
            text,
            settled: beginChatSend(
              hostRef.current.chat.sessionId,
              'an answer waits beside your draft until this chat can take it. Try again once it is sent.',
            ),
          })
        } else {
          editorRef.current?.load(text)
          textRef.current = text
          setHasText(true)
          seed.onTextChange(text)
          setWaiting({ text, skills: [], own: false, folder: null })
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
    sessionId,
    shellRef,
    setWaiting,
  ])

  const stash = useCallback(async () => {
    if (browsedRef.current !== null) {
      setNotice(
        "A message from the queue can't be stashed. Take it out of the queue first.",
      )
      return
    }
    if (arriving.current > 0) {
      // Whoever puts it aside doesn't want it sent any more.
      waitsForFiles.current = null
      if (waiting.current?.own) setWaiting(null)
      setNotice(STASH_WAITS_FOR_FILES)
      return
    }
    const inner = editorRef.current?.editor()
    const words = textRef.current
    const ids = filesRef.current.map(({ id }) => id).join()
    const { text, attachments } = read()
    if (!text && attachments.length === 0) return
    // Before it is stored: a send that waits would go out meanwhile.
    setWaiting(null)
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
    setNotice(null)
    clear()
    hostRef.current.draft.onTextChange('')
    reportFiles([], { reason: 'remove' })
  }, [editorRef, clear, read, reportFiles, setWaiting])

  const unstash = useCallback(
    async ({ id, text, files: stashed }: StashedPrompt) => {
      const read = await Promise.all(
        stashed.map(async ({ name, type, data, offset }) => {
          const file = new File([data], name, { type })
          const [attachment] = await attachmentsFromFiles([file])
          return { ...attachment, offset }
        }),
      )
      const editor = editorRef.current
      const inner = editor?.editor()
      if (!editor || !inner) return false
      if (browsedRef.current !== null) {
        setNotice('First finish the message from the queue that is in the box.')
        return false
      }
      const back = withOwnNames(read, filesRef.current)
      // In the list first: a chip the list doesn't know is not drawn.
      reportFiles([...filesRef.current, ...back.map(withoutOffset)], {
        reason: 'attach',
      })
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
      draft.onTextChange(textRef.current)
      editor.focus()
      return true
    },
    [editorRef, reportFiles],
  )

  return {
    stash,
    unstash,
    say: setNotice,
    files,
    hasContent: hasText || files.length > 0,
    blocked,
    canSend,
    waits: pending?.own === true,
    notice,
    dismissNotice: () => {
      attachCount.current += 1
      setNotice(null)
    },
    submit,
    attach,
    attachFiles,
    history,
    onEditorChange,
    onPaste,
    onCopy,
  }
}
