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
} from '@/lib/attachments/draft-attachments'
import {
  attachmentsFromFiles,
  splitOversized,
} from '@/lib/attachments/from-files'
import { promptPieces } from '@/lib/attachments/placement'
import {
  attachmentsFromPromptClipboard,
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
  type HistoryNavResult,
  nextHistoryTarget,
  queuedTargetFor,
} from '../../queue-history'
import type { ComposerHost, ComposerSubmitPayload } from '../host'
import type { DraftEditorHandle } from './DraftEditor'
import type { SentDraft } from './draft'

function withoutOffset({ offset, ...attachment }: Attachment): Attachment {
  void offset
  return attachment
}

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

  const textRef = useRef(draft.initialText ?? '')
  const [hasText, setHasText] = useState(textRef.current.trim() !== '')
  const [files, setFiles] = useState<Attachment[]>(
    draft.initialAttachments ?? [],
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

  // A send that waits: Enter while the chat still loads, or text another
  // surface sent. Erasing the text takes it back.
  const waiting = useRef(false)
  const heldTexts = useRef<string[]>([])
  const [heldCount, setHeldCount] = useState(0)

  const read = useCallback((): ComposerSubmitPayload => {
    const saved = textRef.current
    const text = saved.trim()
    const sent: SentDraft = editorRef.current?.read() ?? { text: '', chips: [] }
    const lead = saved.length - saved.trimStart().length
    // An unchanged draft keeps its own text, which the places don't measure;
    // its chips lead it.
    const places = new Map(
      sent.text === saved ? sent.chips.map((c) => [c.id, c.offset]) : [],
    )
    return {
      text,
      attachments: filesRef.current.map((file) => {
        const at = places.get(file.id)
        const bare = withoutOffset(file)
        return at === undefined || text === ''
          ? bare
          : { ...bare, offset: Math.min(Math.max(at - lead, 0), text.length) }
      }),
    }
  }, [editorRef])

  const submit = useCallback(
    (beforeSend?: () => void) => {
      const { send: now, queue } = hostRef.current
      const payload = read()
      const empty = payload.text === '' && payload.attachments.length === 0
      const browsed = browsedRef.current
      if (!canSendRef.current) {
        if (now.holdSubmit && browsed === null && payload.text !== '') {
          waiting.current = true
        }
        return
      }
      waiting.current = false
      if (browsed !== null) {
        queue?.onEdit(browsed, empty ? null : payload)
        browse(null)
      } else {
        if (empty) return
        beforeSend?.()
        now.submit(payload)
      }
      clear()
      hostRef.current.draft.onTextChange('')
      // `remove` would delete the files the message now carries.
      reportFiles([], { reason: browsed === null ? 'submit' : 'edit' })
    },
    [browse, clear, read, reportFiles],
  )

  // What waited goes once the composer can send and has a model.
  // biome-ignore lint/correctness/useExhaustiveDependencies: heldCount marks a new held text
  useEffect(() => {
    if (!ready) return
    for (const text of heldTexts.current.splice(0)) {
      hostRef.current.send.submit({ text, attachments: [] })
    }
    // Asking uses the claim up, so only now; an edited draft is theirs to send.
    const decided = hostRef.current.send.claimDraftSend()
    const asked = decided?.trim() && decided === textRef.current
    if (asked || (waiting.current && textRef.current.trim() !== '')) submit()
  }, [ready, heldCount, submit])

  /** The person changed the draft in the editor. */
  const onEditorChange = useCallback(
    (text: string, ids: string[]) => {
      textRef.current = text
      setHasText(text.trim() !== '')
      if (text.trim() === '') waiting.current = false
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
        reportFiles([...kept, ...back], { reason: 'attach' })
      }
    },
    [reportFiles],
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

  const [notice, setNotice] = useState<string | null>(null)
  const attach = useCallback(
    (picked: Attachment[]) => {
      if (picked.length === 0) return
      const { fit, notice: tooBig } = splitOversized(picked)
      setNotice(tooBig)
      if (fit.length === 0) return
      // In the list first: a chip the list doesn't know is not drawn.
      reportFiles([...filesRef.current, ...fit], { reason: 'attach' })
      editorRef.current?.insertChips(
        fit.map((file) => file.id),
        'caret',
      )
    },
    [editorRef, reportFiles],
  )
  const attachFiles = useCallback(
    async (picked: File[]) => {
      if (picked.length > 0) attach(await attachmentsFromFiles(picked))
    },
    [attach],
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
      if (!words || !hasPromptOffsets(payload)) {
        void attachmentsFromPromptClipboard(payload).then(attach)
        // Chips alone carry no words; else the words paste as any text.
        return !words
      }
      const ids = payload.attachments.map(() => uid())
      const pieces = promptPieces(
        words,
        payload.attachments.map((file) => file.offset),
      )
      for (const piece of pieces) {
        if (piece.kind === 'text') editor.insertText(piece.text)
        else editor.insertChips([ids[piece.index]], 'caret', false)
      }
      // The chips show once their files are back.
      void promptClipboardEntries(payload).then((found) => {
        const back = found.flatMap((file, i) =>
          file ? [{ ...file, id: ids[i] }] : [],
        )
        if (back.length > 0) {
          reportFiles([...filesRef.current, ...back], { reason: 'attach' })
        }
      })
      return true
    },
    [attach, editorRef, reportFiles],
  )

  /** Back to an empty draft of the person's own. */
  const drop = useCallback(() => {
    browse(null)
    show([])
    clear()
  }, [browse, clear, show])

  const load = useCallback(
    (result: HistoryNavResult): boolean => {
      if (result.kind === 'noop') return false
      const { target } = result
      const previous = browsedRef.current
      if (previous !== null && previous !== target.id) {
        hostRef.current.queue?.onRelease(previous)
      }
      browse(target.id)
      const count = browseCount.current
      show(target.attachments)
      textRef.current = target.text
      setHasText(target.text.trim() !== '')
      editorRef.current?.load(
        target.text,
        target.attachments.map((file) => file.id),
      )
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
    const off = [
      registerComposer(composerId, sessionId),
      onComposerAttach((picked) => void attachFiles(picked), composerId),
      onComposerFocusRequest(() => editorRef.current?.focus(), composerId),
      onComposerInsert(({ text, inline, submit: sends, focus }) => {
        const drafting =
          textRef.current.trim() !== '' || filesRef.current.length > 0
        if (sends && drafting) {
          heldTexts.current.push(text)
          setHeldCount((count) => count + 1)
          return
        }
        editorRef.current?.append(text, inline === true)
        if (focus !== false) editorRef.current?.focus()
        if (!sends) return
        if (readyRef.current) submit()
        else waiting.current = true
      }, composerId),
    ]
    return () => {
      for (const stop of off) stop()
    }
  }, [attachFiles, composerId, editorRef, externalInput, sessionId, submit])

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
