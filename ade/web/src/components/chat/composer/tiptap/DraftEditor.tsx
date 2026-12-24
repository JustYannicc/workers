import type { Editor } from '@tiptap/core'
import { type EditorState, Selection } from '@tiptap/pm/state'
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
import { surroundSelectionWithMark } from '@/lib/composer-editor/inline-marks'
import { draftText, type OpenedDraft } from '@/lib/composer-editor/opened-draft'
import { serializeSelection } from '@/lib/composer-editor/to-markdown'
import { tokenReplacements } from '@/lib/composer-editor/token-replacements'
import { markAsClipboardEdit } from '@/lib/composer-editor/undo-grouping'
import { WORKSPACE_KEYS_WHILE_SEARCHING } from '@/lib/workspace-keys'
import {
  attachmentIds,
  type ChipPlacement,
  caretToEnd,
  type DraftChip,
  insertChips,
  loadDraft,
  openWithChips,
  type SentDraft,
  sentDraft,
} from './draft'
import { COMPOSER_EXTENSIONS, COMPOSER_SCHEMA } from './extensions'
import { type ComposerKeyHandlers, handleComposerKey } from './keys'
import {
  COMPOSER_ATTACHMENT_NODE,
  type ComposerChips,
  ComposerChipsContext,
} from './nodes'
import { insertDraftText, pastedText } from './paste'
import './draft-editor.css'

export interface DraftEditorHandle {
  focus: () => void
  /** The draft as a message, with each chip's place. */
  read: () => SentDraft
  /** Open another draft; it starts its own undo history. */
  load: (text: string, chips?: readonly DraftChip[]) => void
  insertText: (text: string) => void
  /** Text from another surface, at the end: in the last line, or on its own. */
  append: (text: string, inline: boolean) => void
  insertChips: (
    ids: readonly string[],
    placement: ChipPlacement,
    spaced?: boolean,
  ) => void
  editor: () => Editor | null
}

interface DraftEditorProps {
  ref: Ref<DraftEditorHandle>
  initialText: string
  initialChips: readonly DraftChip[]
  placeholder: string
  ariaLabel: string
  disabled: boolean
  autoFocus: boolean
  chips: ComposerChips
  keys: ComposerKeyHandlers
  /** The person changed the draft: its text, and the chips now in it. */
  onChange: (text: string, chips: string[]) => void
  /** True = the paste was taken (files, a copied prompt). */
  onPaste: (event: ClipboardEvent) => boolean
  /** `chips`: the files in the copied part, placed in its text. */
  onCopy: (event: ClipboardEvent, chips: SentDraft['chips']) => void
}

/** `event` as if Shift were held: a keyboard event's own flag is read-only. */
function withShift(event: KeyboardEvent): KeyboardEvent {
  return Object.defineProperty(event, 'shiftKey', { value: true })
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
  // In the editor from its first render: loaded later, chips would be drawn
  // while React is still mounting this.
  const [initial] = useState(() =>
    openWithChips(COMPOSER_SCHEMA, props.initialText, props.initialChips),
  )
  const opened = useRef<OpenedDraft>(initial)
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
    const text = draftText(doc, opened.current)
    setEmpty(text === '' && ids.length === 0)
    latest.current.onChange(text, ids)
  }

  const editor = useEditor(
    {
      extensions: COMPOSER_EXTENSIONS,
      content: initial.doc.toJSON(),
      editable: !disabled,
      // Pasted text is read as a draft (`insertDraftText`), not by paste rules.
      enablePasteRules: false,
      shouldRerenderOnTransaction: false,
      editorProps: {
        attributes,
        handleKeyDown: (view, event) => {
          const instance = editorRef.current
          if (!instance) return false
          // On iPads ProseMirror hands Enter on later, without its Shift.
          const shiftKey = event.shiftKey || shiftEnter.current
          return handleComposerKey(
            instance,
            view,
            shiftKey === event.shiftKey ? event : withShift(event),
            latest.current.keys,
          )
        },
        // `*`, `_` or a backtick typed over selected words wraps them.
        handleTextInput: (view, from, to, text) => {
          if (view.composing || from === to) return false
          const tr = surroundSelectionWithMark(view.state, from, to, text)
          if (tr) view.dispatch(tr)
          return tr !== null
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
          keydown: (view, event) => {
            shiftEnter.current = event.key === 'Enter' && event.shiftKey
            if (event.key !== 'Escape') return false
            // ProseMirror claims every Escape. True keeps it from doing so,
            // and one no menu wants goes on to the chat, which stops the turn.
            if (view.composing || event.isComposing) event.stopPropagation()
            else if (latest.current.keys.menu(event)) event.preventDefault()
            return true
          },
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
    },
    [],
  )
  const editorRef = useRef<Editor | null>(null)
  const shiftEnter = useRef(false)

  // Text alone goes on the clipboard, as the Markdown the message is.
  const copy = (state: EditorState, event: ClipboardEvent): boolean => {
    const { from, to, empty: nothing } = state.selection
    if (nothing || !event.clipboardData) return false
    event.preventDefault()
    event.clipboardData.setData(
      'text/plain',
      serializeSelection(state.doc, from, to),
    )
    const chips: SentDraft['chips'] = []
    state.doc.nodesBetween(from, to, (node, pos) => {
      if (node.type.name !== COMPOSER_ATTACHMENT_NODE) return
      const offset = pos > from ? serializeSelection(state.doc, from, pos) : ''
      chips.push({ id: node.attrs.id, offset: offset.length })
    })
    latest.current.onCopy(event, chips)
    return true
  }

  // Before paint, so the draft never shows an empty composer first.
  useLayoutEffect(() => {
    editorRef.current = editor
    if (!editor) return
    const { tr, doc } = editor.state
    editor.view.dispatch(tr.setSelection(Selection.atEnd(doc)))
    if (latest.current.autoFocus) editor.view.focus()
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
      load: (text, placed = []) => {
        if (!editor) return
        opened.current = openWithChips(editor.schema, text, placed)
        loadDraft(editor, opened.current)
        setEmpty(text === '' && placed.length === 0)
      },
      insertText: (text) => {
        if (editor) insertDraftText(editor, text)
      },
      append: (text, inline) => {
        if (!editor) return
        caretToEnd(editor, !inline)
        const { $from } = editor.state.selection
        const before = $from.nodeBefore
        const joins = inline && before && !/\s$/.test(before.text ?? '')
        insertDraftText(editor, inline ? `${joins ? ' ' : ''}${text} ` : text)
      },
      insertChips: (ids, placement, spaced) => {
        if (editor) insertChips(editor, ids, placement, spaced)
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
