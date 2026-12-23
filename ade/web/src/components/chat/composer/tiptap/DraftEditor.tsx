import type { Editor } from '@tiptap/core'
import type { EditorState } from '@tiptap/pm/state'
import { EditorContent, useEditor } from '@tiptap/react'
import {
  type Ref,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import { draftText, type OpenedDraft } from '@/lib/composer-editor/opened-draft'
import { serializeSelection } from '@/lib/composer-editor/to-markdown'
import { tokenReplacements } from '@/lib/composer-editor/token-replacements'
import { markAsClipboardEdit } from '@/lib/composer-editor/undo-grouping'
import { WORKSPACE_KEYS_WHILE_SEARCHING } from '@/lib/workspace-keys'
import {
  attachmentIds,
  type ChipPlacement,
  insertChips,
  loadDraft,
  type SentDraft,
  sentDraft,
} from './draft'
import { COMPOSER_EXTENSIONS } from './extensions'
import { type ComposerKeyHandlers, handleComposerKey } from './keys'
import { type ComposerChips, ComposerChipsContext } from './nodes'
import { insertDraftText, pastedText } from './paste'

export interface DraftEditorHandle {
  focus: () => void
  /** The draft as a message, with each chip's place. */
  read: () => SentDraft
  /** Open another text with chips at its head; it starts its own undo history. */
  load: (text: string, chips?: readonly string[]) => void
  insertText: (text: string) => void
  insertChips: (ids: readonly string[], placement: ChipPlacement) => void
  editor: () => Editor | null
}

interface DraftEditorProps {
  ref: Ref<DraftEditorHandle>
  initialText: string
  initialChips: readonly string[]
  placeholder: string
  ariaLabel: string
  disabled: boolean
  autoFocus: boolean
  chips: ComposerChips
  keys: ComposerKeyHandlers
  /** The person changed the draft: its text, and the chips now in it. */
  onChange: (text: string, chips: string[]) => void
  onSelection?: (state: EditorState) => void
  /** True = the paste was taken (files, a copied prompt). */
  onPaste: (event: ClipboardEvent) => boolean
  onCopy: (event: ClipboardEvent, chips: string[]) => void
}

/**
 * The composer's editor. It owns the text: React hears of a change but never
 * sends the text back, so typing re-renders nothing but what listens.
 */
export function DraftEditor(props: DraftEditorProps) {
  const { ref, placeholder, ariaLabel, disabled, chips } = props
  // The editor is built once; its handlers read the current props here.
  const latest = useRef(props)
  useLayoutEffect(() => {
    latest.current = props
  })
  const opened = useRef<OpenedDraft | null>(null)
  const [empty, setEmpty] = useState(
    props.initialText === '' && props.initialChips.length === 0,
  )

  const attributes = useMemo(
    () => ({
      class: 'composer-editor composer-rich px-3 py-2',
      role: 'textbox',
      'aria-multiline': 'true',
      'aria-label': ariaLabel,
      'aria-placeholder': placeholder,
      // The workspace's chords pass through the caret.
      'data-keybindings-allow': WORKSPACE_KEYS_WHILE_SEARCHING,
    }),
    [ariaLabel, placeholder],
  )

  const report = (editor: Editor) => {
    const { doc } = editor.state
    const ids = attachmentIds(doc)
    const text = opened.current ? draftText(doc, opened.current) : ''
    setEmpty(text === '' && ids.length === 0)
    latest.current.onChange(text, ids)
  }

  const editor = useEditor(
    {
      extensions: COMPOSER_EXTENSIONS,
      editable: !disabled,
      // Pasted text is read as a draft (`insertDraftText`), not by paste rules.
      enablePasteRules: false,
      shouldRerenderOnTransaction: false,
      editorProps: {
        attributes,
        handleKeyDown: (view, event) => {
          const instance = editorRef.current
          if (!instance) return false
          return handleComposerKey(instance, view, event, latest.current.keys)
        },
        handlePaste: (_view, event) => {
          const instance = editorRef.current
          if (!instance || !event.clipboardData) return false
          if (latest.current.onPaste(event)) return true
          const text = pastedText(event.clipboardData)
          if (!text) return false
          insertDraftText(instance, text)
          return true
        },
        handleDrop: (view, event, _slice, moved) => {
          const instance = editorRef.current
          const data = event.dataTransfer
          // Files belong to the pane's drop zone, moves to ProseMirror.
          if (!instance || moved || !data || data.files.length > 0) return false
          const text = pastedText(data)
          const at = view.posAtCoords({
            left: event.clientX,
            top: event.clientY,
          })
          if (!text || !at) return false
          instance.commands.setTextSelection(at.pos)
          view.focus()
          insertDraftText(instance, text)
          return true
        },
        handleDOMEvents: {
          copy: (view, event) => copy(view.state, event),
          cut: (view, event) => {
            if (!view.editable || !copy(view.state, event)) return false
            view.dispatch(
              markAsClipboardEdit(view.state.tr.deleteSelection(), 'cut'),
            )
            return true
          },
        },
      },
      onUpdate: ({ editor: updated }) => {
        // A token finished by typing, or handed over as text, becomes its chip.
        const found = updated.view.composing
          ? []
          : tokenReplacements(updated.state.doc)
        if (found.length > 0) {
          const tr = updated.state.tr.setMeta('addToHistory', false)
          for (const { from, to, node } of found) tr.replaceWith(from, to, node)
          updated.view.dispatch(tr)
          return
        }
        report(updated)
      },
      onSelectionUpdate: ({ editor: updated }) =>
        latest.current.onSelection?.(updated.state),
    },
    [],
  )
  const editorRef = useRef<Editor | null>(null)

  // Text alone goes on the clipboard, as the Markdown the message is.
  const copy = (state: EditorState, event: ClipboardEvent): boolean => {
    const { from, to, empty: nothing } = state.selection
    if (nothing || !event.clipboardData) return false
    event.preventDefault()
    event.clipboardData.setData(
      'text/plain',
      serializeSelection(state.doc, from, to),
    )
    latest.current.onCopy(event, attachmentIds(state.doc.cut(from, to)))
    return true
  }

  // Before paint, so the draft never shows an empty composer first.
  useLayoutEffect(() => {
    editorRef.current = editor
    if (!editor || opened.current) return
    const { initialText, initialChips, autoFocus } = latest.current
    opened.current = loadDraft(editor, initialText, initialChips)
    if (autoFocus) editor.view.focus()
  }, [editor])

  useEffect(() => {
    editor?.setEditable(!disabled, false)
  }, [editor, disabled])

  useLayoutEffect(() => {
    editor?.view.setProps({ attributes })
  }, [editor, attributes])

  useImperativeHandle(
    ref,
    () => ({
      focus: () => editor?.view.focus(),
      read: () =>
        editor ? sentDraft(editor.state.doc) : { text: '', chips: [] },
      load: (text, ids = []) => {
        if (!editor) return
        opened.current = loadDraft(editor, text, ids)
        setEmpty(text === '' && ids.length === 0)
      },
      insertText: (text) => {
        if (editor) insertDraftText(editor, text)
      },
      insertChips: (ids, placement) => {
        if (editor) insertChips(editor, ids, placement)
      },
      editor: () => editor,
    }),
    [editor],
  )

  return (
    <ComposerChipsContext value={chips}>
      <div className="relative">
        <EditorContent editor={editor} />
        {empty ? (
          <div aria-hidden className="composer-placeholder px-3 py-2">
            {placeholder}
          </div>
        ) : null}
      </div>
    </ComposerChipsContext>
  )
}
