import {
  type RefObject,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { uid } from '@/hooks/use-conversations'
import {
  type DraftAttachmentChange,
  mergeSyncedAttachments,
  restoredDraftAttachment,
} from '@/lib/attachments/draft-attachments'
import {
  attachmentsFromFiles,
  splitOversized,
} from '@/lib/attachments/from-files'
import {
  hasPromptOffsets,
  promptClipboardEntries,
  promptClipboardPayload,
  readPromptClipboard,
  writePromptClipboard,
} from '@/lib/attachments/prompt-clipboard'
import {
  onComposerAttach,
  onComposerFocusRequest,
  onComposerInsert,
  registerComposer,
} from '@/lib/composer-insert'
import type { Attachment } from '@/types/chat'
import {
  type ComposerDraft,
  draftToReturn,
  type HistoryNavResult,
  nextHistoryTarget,
  queuedTargetFor,
} from '../../queue-history'
import type { ComposerHost, ComposerSubmitPayload } from '../host'
import { isInCodeBlock } from './code-position'
import type { DraftEditorHandle } from './DraftEditor'
import type { ChipPlacement, SentDraft } from './draft'

function withoutOffset({ offset, ...attachment }: Attachment): Attachment {
  void offset
  return attachment
}

const WAITS_FOR_FILES = 'This goes out as soon as its files are here.'
const FILES_FIRST =
  'Your files are still being read. Open the message once they are here.'

/**
 * Everything about the draft but its looks: the files in it, the queued
 * message being edited, and when a send goes. The rules are the host's
 * (`composer/host`), and each protects something a person wrote.
 */
export function useDraftState(
  host: ComposerHost,
  editorRef: RefObject<DraftEditorHandle | null>,
) {
  const { chat, draft, send } = host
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

  // The queued message in the editor; `null` = the person's own draft.
  const browsedRef = useRef<string | null>(null)
  // Each browse is numbered, so a late answer never settles a newer one.
  const browseCount = useRef(0)
  const browse = useCallback((id: string | null) => {
    browseCount.current += 1
    browsedRef.current = id
    hostRef.current.onBrowseQueued(id)
  }, [])

  const reportFiles = useCallback(
    (next: Attachment[], change: DraftAttachmentChange) => {
      show(next)
      waiting.current = null
      if (browsedRef.current === null) {
        hostRef.current.draft.onAttachmentsChange(next, change)
      }
    },
    [show],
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

  // The draft a send waits for: an Enter while the chat still loads, or an
  // answer with nowhere to go yet. Once it changes, it is the person's again.
  const waiting = useRef<string | null>(null)
  // Whether the send that waits, here or for its files, was asked to do the
  // opposite of the follow-up setting.
  const waitsOpposite = useRef(false)
  // How many pastes and drops still have files on their way, and the draft whose
  // send waits for them: without them it would be another message.
  const arriving = useRef(0)
  const waitsForFiles = useRef<string | null>(null)
  // The send came while an input method was writing a word: finishing that word
  // changes the draft, and is no change of mind.
  const sentInWord = useRef(false)

  const read = useCallback((): ComposerSubmitPayload => {
    // An unchanged draft keeps its own spelling, unless files sit in it:
    // their places are measured in the document's.
    const sent: SentDraft | undefined =
      filesRef.current.length > 0 ? editorRef.current?.read() : undefined
    const written = sent?.text ?? textRef.current
    const text = written.trim()
    const lead = written.length - written.trimStart().length
    const places = new Map(sent?.chips.map((c) => [c.id, c.offset]))
    return {
      text,
      attachments: filesRef.current.map((file) => {
        const at = places.get(file.id)
        return at === undefined || text === ''
          ? file
          : { ...file, offset: Math.min(Math.max(at - lead, 0), text.length) }
      }),
    }
  }, [editorRef])

  // The draft a queued message was opened beside. The host has it too; this one
  // knows where its files sit.
  const aside = useRef<ComposerDraft | null>(null)
  // The words of the queued message as it was opened.
  const openedText = useRef('')
  /** The queued message has left the editor: back to the person's own draft. */
  const returnToDraft = useCallback(() => {
    const back = draftToReturn(aside.current, hostRef.current.draft.stored?.())
    aside.current = null
    browse(null)
    show(back.attachments.map(withoutOffset))
    textRef.current = back.text
    setHasText(back.text.trim() !== '')
    editorRef.current?.load(back.text, back.attachments)
    // What was to go out with the files is gone; they must not go alone.
    waitsForFiles.current = null
  }, [browse, editorRef, show])

  const submit = useCallback(
    (beforeSend?: () => void, opposite = false) => {
      const { send: now, queue } = hostRef.current
      const payload = read()
      const empty = payload.text === '' && payload.attachments.length === 0
      const browsed = browsedRef.current
      if (!canSendRef.current) {
        if (now.holdSubmit && browsed === null && payload.text !== '') {
          waiting.current = textRef.current
          waitsOpposite.current = opposite
        }
        return
      }
      if (arriving.current > 0) {
        waitsForFiles.current = textRef.current
        waitsOpposite.current = opposite
        sentInWord.current =
          editorRef.current?.editor()?.view.composing ?? false
        setNotice(WAITS_FOR_FILES)
        return
      }
      waiting.current = null
      if (browsed !== null) {
        queue?.onEdit(browsed, empty ? null : payload)
        returnToDraft()
        return
      }
      if (empty) return
      beforeSend?.()
      now.submit(opposite ? { ...payload, opposite } : payload)
      clear()
      hostRef.current.draft.onTextChange('')
      // `remove` would delete the files the message now carries.
      reportFiles([], { reason: 'submit' })
    },
    [clear, editorRef, read, reportFiles, returnToDraft],
  )

  // What waited goes once the composer can send and has a model.
  useEffect(() => {
    if (!ready) return
    const { claimDraftSend, heldSends } = hostRef.current.send
    // Asking uses the claim up, so only now, and also when it is not needed:
    // left over, it would send the next composer's draft.
    const claimed = claimDraftSend()
    const decided = waiting.current ?? claimed
    if (decided?.trim() && decided === textRef.current) {
      submit(undefined, waiting.current !== null && waitsOpposite.current)
    }
    for (const text of heldSends.current.splice(0)) {
      hostRef.current.send.submit({ text, attachments: [] })
    }
  }, [ready, submit])

  /** The person changed the draft in the editor. */
  const onEditorChange = useCallback(
    (text: string, ids: string[]) => {
      textRef.current = text
      setHasText(text.trim() !== '')
      if (waiting.current !== text) waiting.current = null
      if (waitsForFiles.current !== null && waitsForFiles.current !== text) {
        waitsForFiles.current = sentInWord.current ? text : null
        if (!sentInWord.current) setNotice(null)
      }
      if (browsedRef.current === null) {
        hostRef.current.draft.onTextChange(text)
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
        reportFiles([...kept, ...files], { reason: 'attach' })
      }
    },
    [reportFiles],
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

  /** False when one was too big and stayed out; the notice says so. */
  const attach = useCallback(
    (picked: Attachment[], placement: ChipPlacement = 'caret') => {
      if (picked.length === 0) return true
      const { fit, notice: tooBig } = splitOversized(picked)
      setNotice(tooBig)
      if (fit.length === 0) return false
      // In the list first: a chip the list doesn't know is not drawn.
      reportFiles([...filesRef.current, ...fit], { reason: 'attach' })
      editorRef.current?.insertChips(
        fit.map((file) => file.id),
        placement,
      )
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
      const sends = waitsForFiles.current !== null
      const whole = take(found ?? []) !== false
      waitsForFiles.current = null
      if (!whole) return
      if (found === null || found.includes(null)) {
        setNotice('A file is gone. Attach it again, or send without it.')
      } else if (sends && arriving.current > 0) {
        waitsForFiles.current = textRef.current
        setNotice(WAITS_FOR_FILES)
      } else if (sends) {
        setNotice(null)
        submitRef.current(undefined, waitsOpposite.current)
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
          reportFiles([...filesRef.current, ...back], { reason: 'attach' })
        }
      })
      return true
    },
    [attach, editorRef, receive, reportFiles],
  )

  const load = useCallback(
    (result: HistoryNavResult): boolean => {
      // Files on their way belong to the draft they were pasted in.
      if (result.kind === 'noop' || arriving.current > 0) return false
      const { target } = result
      const previous = browsedRef.current
      if (previous !== null && previous !== target.id) {
        hostRef.current.queue?.onRelease(previous)
      }
      if (target.id === null) {
        returnToDraft()
        return true
      }
      if (previous === null) aside.current = read()
      openedText.current = target.text.trim()
      browse(target.id)
      const count = browseCount.current
      show(target.attachments.map(withoutOffset))
      textRef.current = target.text
      setHasText(target.text.trim() !== '')
      editorRef.current?.load(target.text, target.attachments)
      const { id } = target
      void hostRef.current.queue?.onReserve(id).then((reserved) => {
        if (reserved || browseCount.current !== count) return
        // It already went to the agent: a copy would send it twice. What was
        // typed until the answer came is kept.
        const text = textRef.current.trim()
        if (text !== openedText.current) {
          hostRef.current.queue?.onAbandon(id, {
            text,
            attachments: filesRef.current,
          })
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
      // It went to the agent as it was; what was changed in it is kept.
      const payload = read()
      if (payload.text !== openedText.current) {
        hostRef.current.queue?.onAbandon(id, payload, true)
      }
      returnToDraft()
    }
  }, [queued, read, returnToDraft])

  const history = useCallback(
    (direction: 'up' | 'down') =>
      load(
        nextHistoryTarget(
          hostRef.current.queue?.messages ?? [],
          browsedRef.current,
          textRef.current,
          direction,
          filesRef.current,
        ),
      ),
    [load],
  )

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
      if (arriving.current > 0) setNotice(FILES_FIRST)
      load(
        queuedTargetFor(
          hostRef.current.queue?.messages ?? [],
          browsedRef.current,
          textRef.current,
          request.id,
          filesRef.current,
        ),
      )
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
      registerComposer(composerId, sessionId),
      onComposerAttach((picked) => void attachFiles(picked), composerId),
      onComposerFocusRequest(() => editorRef.current?.focus(), composerId),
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
        // if nothing is written there, else beside what is.
        const { send: now, draft: seed } = hostRef.current
        if (readyRef.current) {
          now.submit({ text, attachments: [] })
        } else if (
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
          waiting.current = text
          waitsOpposite.current = false
        }
      }, composerId),
    ]
    return () => {
      write()
      for (const stop of off) stop()
    }
  }, [attachFiles, composerId, editorRef, externalInput, sessionId])

  return {
    files,
    hasContent: hasText || files.length > 0,
    blocked,
    canSend,
    notice,
    dismissNotice: () => setNotice(null),
    submit,
    attach,
    attachFiles,
    history,
    onEditorChange,
    onPaste,
    onCopy,
  }
}
