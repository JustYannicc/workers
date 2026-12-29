import { PreviewCard } from '@base-ui/react/preview-card'
import {
  ArrowUpRight,
  ChevronRight,
  CircleAlert,
  Flag,
  ImageIcon,
  ImageOff,
  Info,
  Sparkles,
  TriangleAlert,
} from '@iii-workers/icons'
import type { Element, Root, RootContent, Text } from 'hast'
import {
  type ComponentPropsWithoutRef,
  createContext,
  type MouseEvent,
  isValidElement,
  memo,
  type ReactElement,
  type ReactNode,
  useContext,
  useId,
  useMemo,
  useRef,
  useState,
} from 'react'
import { createPortal } from 'react-dom'
// The synchronous renderer is a plain function (no hooks): options in, a
// React element out, which is what lets a parsed reply be kept and reused.
import renderMarkdownTree, {
  type Components,
  defaultUrlTransform,
  type Options,
  type UrlTransform,
} from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { useFileLinkMenu } from '@/components/chat/FileLinkMenu'
import { InlinePicture } from '@/components/chat/InlinePicture'
import { FileChoiceMenu } from '@/components/chat/FileChoiceMenu'
import { FileMentionPill } from '@/components/chat/lexical/FileMentionNode'
import { FunctionMentionPill } from '@/components/chat/lexical/FunctionMentionNode'
import { SlashCommandPill } from '@/components/chat/lexical/SlashCommandNode'
import { useItemLink } from '@/components/chat/linked-item-look'
import { ChatAddress } from '@/components/chat/mentions/ChatAddress'
import { WorkerMentionPill } from '@/components/chat/mentions/WorkerMentionPill'
import { FolderGlyph } from '@/components/projects/ProjectDot'
import { PlacedChip } from '@/components/chat/PlacedChips'
import { SecretPill } from '@/components/chat/pasted-keys/SecretPill'
import { Button } from '@/components/shadcn/button'
import { CodeBlock } from '@/components/ui/CodeBlock'
import { Formula } from '@/components/ui/Formula'
import { MarkdownTable } from '@/components/ui/MarkdownTable'
import { Kbd } from '@/components/ui/Kbd'
import {
  MermaidDiagram,
  MermaidStreamingContext,
} from '@/components/ui/MermaidDiagram'
import { Pressable } from '@/components/ui/Pressable'
import {
  TableBody,
  TableCaption,
  TableCell,
  TableFooter,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/Table'
import { useFreeEscape } from '@/hooks/use-free-escape'
import { errText } from '@/lib/errors'
import { fenceTitle, LINES } from '@/lib/fence-title'
import { useWebLink } from '@/hooks/use-web-link'
import { chatFromLink } from '@/lib/chat-link'
import {
  CHIP_MARK_CLASS,
  OPEN,
  rehypeChipMarks,
} from '@/lib/attachments/chip-marks'
import {
  type FileMentionRef,
  parseFileMentionInner,
} from '@/lib/file-mention-token'
import { FilesOpenContext, useOpenMessageFile } from '@/lib/file-navigation'
import { SeveralFilesError } from '@/lib/find-chat-file'
import { treeRuns } from '@/lib/find-text'
import {
  inlineCodeKind,
  inlineFileIcon,
  inlineFileIconSvg,
} from '@/lib/inline-code-kind'
import { pictureMarkdown } from '@/lib/markdown-copy'
import {
  markdownFileLinkError,
  parseMarkdownFileLink,
  parseMarkdownFolderLink,
} from '@/lib/markdown-file-link'
import { type NoteKind, remarkNotes } from '@/lib/markdown-notes'
import { type MathChunk, useMath } from '@/lib/math/load'
import { fragmentTarget, rehypeHeadingIds } from '@/lib/markdown-fragments'
import { rehypeTextDirection } from '@/lib/markdown-text-direction'
import { rehypeTags } from '@/lib/markdown-tags'
import { findMentions } from '@/lib/mentions/token'
import { NEUTRAL_SURFACE } from '@/lib/neutral-surface'
import {
  mayBeItem,
  openItemHere,
  useNeedsOpener,
  WhenItemOpens,
} from '@/lib/open-item'
import {
  findProsePaths,
  pathMayFollow,
  shortPathLabel,
} from '@/lib/prose-paths'
import { keptReferences } from '@/lib/pasted-keys/store'
import { remotePictureHost } from '@/lib/remote-picture'
import { SKILL_PREFIX, SKILL_TOKEN_SOURCE } from '@/lib/slash-commands'
import {
  openStorageLink,
  parseStorageLink,
  type StorageLink,
  storageLinkLabel,
} from '@/lib/storage-link'
import {
  type BlockRange,
  createStreamingMarkdown,
  type ParsedMarkdown,
} from '@/lib/streaming-markdown'
import { useFileOpening } from '@/lib/use-file-opening'
import { cn } from '@/lib/utils'

interface MarkdownProps {
  children: string
  className?: string
  streaming?: boolean
  /**
   * Draw formulas, on a device that has them on. A formula can hide what was
   * written (a `%` starts a comment), so only an assistant's reply asks for
   * it, and not in the side chat of a decision.
   */
  formulas?: boolean
}

/* Matches `@fn(<id>)` (id excludes whitespace and `)`), `#file(<path>)`
   (path excludes `)` — file names may carry spaces) or a `/skill:<id>`
 invocation (the composer's own token shape, see `slash-commands`).
 Tolerates trailing punctuation outside the parens / after the id. The
 pattern is intentionally defensive: we never accept arbitrary content
 inside the parens, so the pill can't be smuggled into otherwise-safe
 markdown. */
const MENTION_RE = new RegExp(
  String.raw`@fn\(([^)\s]+)\)|#file\(([^)]+)\)|${SKILL_TOKEN_SOURCE}`,
  'g',
)

/* Inline rehype plugin: walks the hast tree and splits any `text` node that
 contains `@fn(<id>)`, `#file(<path>)`, `/skill:<id>` or a whole path with
 a line into a mix of leftover text + a marker `span` element carrying the mention payload. The
 actual pill rendering happens in the `span` component override below.
 Code / pre subtrees stay verbatim; anchors are skipped to avoid nesting
 interactive mentions inside links. */
/** Transform prose mentions into pills while leaving literal code and link labels intact. */
function rehypeFnMention({ writing = false } = {}) {
  return (tree: Root, file: { value?: unknown }) => {
    const source = typeof file.value === 'string' ? file.value : ''
    walk(tree, true, writing ? source.length : -1)
  }
}

/**
 * Whether a path may begin where this node does. Markdown cuts
 * `src/__tests__/a/b.ts:3` or `src/<name>/a/b.ts:3` into pieces, and the last
 * one only looks like a whole path. `first` is the answer for the start of the
 * parent.
 */
function pathMayBegin(before: RootContent | undefined, first: boolean) {
  if (!before) return first
  if (before.type === 'text') return pathMayFollow(before.value)
  if (before.type === 'element') return before.tagName === 'br'
  return 'value' in before && /^<br\s*\/?>$/i.test(String(before.value))
}

/**
 * Rewrite mention text without creating nested interactive elements or
 * modifying code blocks. `end` is where a text still being written ends.
 */
function walk(node: Root | Element, first: boolean, end: number): void {
  if (
    node.type === 'element' &&
    (node.tagName === 'code' || node.tagName === 'pre' || node.tagName === 'a')
  ) {
    return
  }
  const children = node.children as RootContent[]
  for (let i = 0; i < children.length; i++) {
    const child = children[i]
    const begins = pathMayBegin(children[i - 1], first)
    if (child.type === 'text') {
      const last = child.position?.end.offset === end
      const parts = splitMention(child.value, begins, last)
      if (parts.length > 0) {
        children.splice(i, 1, ...parts)
        i += parts.length - 1
      }
    } else if (child.type === 'element') {
      // A pair of `~` around text is often two home folders: `~/a and ~/b`.
      const inline = child.tagName === 'em' || child.tagName === 'strong'
      walk(child, child.tagName !== 'del' && (!inline || begins), end)
    }
  }
}

/* hast's `className` lands as either `string[]` or a space-joined `string`,
 depending on how it was parsed. Extract the fence language from either shape.
   (Typed `unknown` on purpose: current @types/hast declares only the array
 shape, but the string shape still occurs at runtime.) */
function codeLanguage(node: Element): string | undefined {
  const cls: unknown = node.properties?.className
  const classes = Array.isArray(cls)
    ? cls
    : typeof cls === 'string'
      ? cls.split(/\s+/)
      : []
  return classes
    .find(
      (name): name is string =>
        typeof name === 'string' && name.startsWith('language-'),
    )
    ?.slice('language-'.length)
    .toLowerCase()
}

/** A code block's source as written, read before code/mention rendering. */
export function codeFence(
  pre: Element | undefined,
): { source: string; language?: string } | null {
  const code = pre?.children?.[0]
  if (code?.type !== 'element' || code.tagName !== 'code') return null
  const source = code.children
    .filter((child) => child.type === 'text')
    .map((child) => child.value)
    .join('')
    .replace(/\n$/, '')
  return { source, language: codeLanguage(code) || undefined }
}

/** The formula `lib/math/remark-math.ts` made of this element, if it did. */
function drawFormula(node: Element | undefined): ReactElement | null {
  const source = node?.properties?.dataMathSource
  if (!node || typeof source !== 'string') return null
  const classes = node.properties.className
  const tex = node.children
    .map((child) => (child.type === 'text' ? child.value : ''))
    .join('')
  return (
    <Formula
      tex={tex}
      source={source}
      display={Array.isArray(classes) && classes.includes('math-display')}
    />
  )
}

interface MentionSpan {
  index: number
  length: number
  element: Element
}

/* Built-in mentions: `@fn(<id>)`, `#file(<path>)`, `/skill:<id>`. */
function builtinMentionSpans(value: string): MentionSpan[] {
  if (
    !value.includes('@fn(') &&
    !value.includes('#file(') &&
    !value.includes(SKILL_PREFIX)
  ) {
    return []
  }
  const spans: MentionSpan[] = []
  /* matchAll iterates with stateless semantics on a /g regex, so we don't
 have to babysit MENTION_RE.lastIndex between calls. */
  for (const m of value.matchAll(MENTION_RE)) {
    /* Group 1 = `@fn` id, group 2 = `#file` path, group 3 = skill id (the
 alternation makes exactly one of them defined per match). */
    const className =
      m[1] !== undefined
        ? 'fn-mention'
        : m[2] !== undefined
          ? 'file-mention'
          : 'skill-mention'
    spans.push({
      index: m.index ?? 0,
      length: m[0].length,
      element: {
        type: 'element',
        tagName: 'span',
        properties: { className: [className] },
        children: [{ type: 'text', value: m[1] ?? m[2] ?? m[3] }],
      },
    })
  }
  return spans
}

/* A kept secret: the whole sentence that refers to it reads as its name. */
function secretSpans(value: string): MentionSpan[] {
  return keptReferences(value).map(({ name, from, to }) => ({
    index: from,
    length: to - from,
    element: {
      type: 'element',
      tagName: 'span',
      properties: { className: ['secret-mention'] },
      children: [{ type: 'text', value: name }],
    },
  }))
}

/* Worker-defined mentions: `@<provider>(id="<id>")`. Markdown has already
 applied its backslash escapes by now, so an id holding a quote or a
 backslash (never the case for the uuids and keys providers use) does not
 render as a pill here; the composer and the agent read the raw text. */
function workerMentionSpans(value: string): MentionSpan[] {
  return findMentions(value).map((m) => ({
    index: m.index,
    length: m.token.length,
    element: {
      type: 'element',
      tagName: 'span',
      properties: {
        className: ['worker-mention'],
        dataMentionName: m.name,
        dataMentionId: m.id,
      },
      children: [{ type: 'text', value: m.token }],
    },
  }))
}

/* A file named by its whole path and a line. The text stays inside, so where
 no chat can open it, it reads as it was written. */
function prosePathSpans(
  value: string,
  begins: boolean,
  unfinished: boolean,
): MentionSpan[] {
  // The end of a text still being written may be half a line number.
  const end = unfinished ? value.replace(/[-–:]$/, '').length : Infinity
  const found = findProsePaths(value).filter(
    ({ index, text }) => (begins || index > 0) && index + text.length < end,
  )
  return found.map(({ index, text }) => ({
    index,
    length: text.length,
    element: {
      type: 'element',
      tagName: 'span',
      properties: { className: ['prose-path'] },
      children: [{ type: 'text', value: text }],
    },
  }))
}

function splitMention(
  value: string,
  begins: boolean,
  unfinished: boolean,
): Array<Text | Element> {
  const spans = [
    ...builtinMentionSpans(value),
    ...workerMentionSpans(value),
    ...prosePathSpans(value, begins, unfinished),
    ...secretSpans(value),
  ]
  if (spans.length === 0) return []
  spans.sort((a, b) => a.index - b.index)
  const out: Array<Text | Element> = []
  let last = 0
  for (const span of spans) {
    // Overlapping matches cannot both be pills; the earlier one wins.
    if (span.index < last) continue
    if (span.index > last) {
      out.push({ type: 'text', value: value.slice(last, span.index) })
    }
    out.push(span.element)
    last = span.index + span.length
  }
  if (last < value.length) {
    out.push({ type: 'text', value: value.slice(last) })
  }
  return out
}

export const linkClassName =
  'chat-prose-link text-ink underline decoration-1 underline-offset-3 transition-colors'

/** Where somebody can write: a field, the message box, the IDE's editor, which is
    neither in Chrome, or a page in a frame, which doesn't say. */
const WRITING =
  'input, textarea, iframe, [role="textbox"], [contenteditable]:not([contenteditable="false"])'

/**
 * Open a validated local reference and announce recoverable failures beside
 * its label. `look` is what the button wears: a prose `link`, an
 * `inline-file` code chip, or a file `mention` pill. A right click opens its
 * menu, and so does a click when there's nothing to look at. A picture opens
 * over the chat.
 */
function FileReferenceButton({
  reference,
  problem,
  href = '',
  look,
  className,
  dir,
  children,
  title,
}: {
  reference?: FileMentionRef | null
  problem?: string | null
  /** The address the Markdown wrote; none for a file name in inline code. */
  href?: string
  look: 'link' | 'inline-file' | 'mention' | 'code-head'
  className?: string
  dir?: string
  children: ReactNode
  title: string
}) {
  const several = useRef<SeveralFilesError>(null)
  const {
    open: openFile,
    feedback,
    errorId,
  } = useFileOpening((cause) => {
    several.current = cause
  })
  const button = useRef<HTMLButtonElement>(null)
  // A folder has nothing to download, only a file does.
  const isFile = !problem && !reference?.path.endsWith('/')
  const menu = useFileLinkMenu(button, isFile ? reference : null)
  const [choice, setChoice] = useState<{
    of: SeveralFilesError
    open: boolean
  }>()
  const open = async (path?: string) => {
    // Somebody who began to write meanwhile, also when they are back by then, no
    // longer waits for a menu. The focus also moves by itself: a menu that closes
    // gives it back to its own link.
    const isWriting = (at: EventTarget | null) =>
      at instanceof Element && at.closest(WRITING) !== null
    const focused = document.activeElement
    let left = false
    const onFocus = ({ target }: FocusEvent) => {
      if (target !== focused && isWriting(target)) left = true
    }
    document.addEventListener('focusin', onFocus)
    several.current = null
    try {
      await openFile?.(
        reference && path ? { ...reference, path } : reference,
        problem,
      )
    } finally {
      document.removeEventListener('focusin', onFocus)
    }
    if (!several.current) return
    const now = document.activeElement
    if (!left && (now === focused || !isWriting(now)))
      setChoice({ of: several.current, open: true })
  }
  return (
    <>
      <Pressable
        ref={button}
        className={cn(
          look === 'link' &&
            'chat-prose-link cursor-pointer text-start break-words text-ink underline decoration-1 underline-offset-3 transition-colors focus-visible:ring-3 focus-visible:outline-none focus-visible:outline-ring',
          look === 'inline-file' && 'chat-inline-file-button',
          look === 'code-head' &&
            'min-w-0 cursor-pointer text-left hover:text-ink',
          look === 'mention' &&
            'inline-flex cursor-pointer rounded-xs align-middle hover:bg-surface-hover focus-visible:ring-3 focus-visible:outline-none focus-visible:outline-ring',
          className,
        )}
        data-markdown-href={href}
        dir={dir}
        title={
          menu?.insteadOfOpening
            ? `${reference?.path}: file options`
            : menu?.openPicture
              ? `view ${reference?.path}`
              : title
        }
        aria-describedby={errorId}
        {...menu?.trigger}
        onClick={() => {
          if (menu?.insteadOfOpening) menu.openAtButton()
          else if (menu?.openPicture) menu.openPicture()
          else void open()
        }}
      >
        <InsideLink.Provider value={true}>{children}</InsideLink.Provider>
      </Pressable>
      {choice ? (
        <FileChoiceMenu
          choice={choice.of}
          open={choice.open}
          onOpenChange={(open) => setChoice({ ...choice, open })}
          link={button}
          onChoose={(path) => void open(path)}
        />
      ) : null}
      {feedback}
      {menu?.content}
    </>
  )
}

/**
 * Open an `iii://storage/…` reference (the Storage page at the object, see
 * lib/storage-link) and say beside it why it could not, like a file
 * reference. The click opens it directly: a new tab, when one is needed,
 * must open within the click.
 */
function StorageLinkButton({
  link,
  href = '',
  look,
  className,
  dir,
  children,
}: {
  link: StorageLink
  /** The address the Markdown wrote; none for a reference in inline code. */
  href?: string
  look: 'link' | 'inline-file'
  className?: string
  dir?: string
  children: ReactNode
}) {
  const [error, setError] = useState<string | null>(null)
  const id = useId()
  return (
    <>
      <Pressable
        className={cn(
          look === 'link' &&
            'chat-prose-link cursor-pointer text-start break-words text-ink underline decoration-1 underline-offset-3 transition-colors focus-visible:ring-3 focus-visible:outline-none focus-visible:outline-ring',
          look === 'inline-file' && 'chat-inline-file-button',
          className,
        )}
        data-markdown-href={href}
        dir={dir}
        title={`open ${storageLinkLabel(link)} in Storage`}
        aria-describedby={error ? id : undefined}
        onClick={(event) => {
          // A link around it opens nothing more (one tab, one page).
          event.stopPropagation()
          setError(null)
          openStorageLink(link).catch((cause: unknown) => {
            setError(
              cause
                ? errText(cause)
                : 'Could not open this storage link. Try again.',
            )
          })
        }}
      >
        <InsideLink.Provider value={true}>{children}</InsideLink.Provider>
      </Pressable>
      {error ? (
        <span
          id={id}
          role="alert"
          dir="auto"
          className="ms-2 break-words text-xs text-alert"
        >
          {error}
        </span>
      ) : null}
    </>
  )
}

/** Inside a link: inline code in its label opens nothing of its own, so
    `[`src/a.ts:3`](src/a.ts#L3)` is one button, not two nested. */
const InsideLink = createContext(false)

/** Inline code that is exactly one storage reference (no spaces around or in it). */
const STORAGE_TOKEN_RE = /^iii:\/\/storage\/\S+$/i

/** Where a held picture inside a link puts its button: after the link, since
    a button can't sit in a link or in another button. Undefined outside a
    link; null until the place is mounted. */
const PictureButtonSlot = createContext<HTMLElement | null | undefined>(
  undefined,
)

function hasPicture(node: Element | undefined): boolean {
  return !!node?.children.some(
    (child) =>
      child.type === 'element' &&
      (child.tagName === 'img' || hasPicture(child)),
  )
}

function MarkdownLink({
  node,
  ...link
}: ComponentPropsWithoutRef<'a'> & { node?: Element }) {
  const [slot, setSlot] = useState<HTMLElement | null>(null)
  if (!hasPicture(node)) return <LinkTarget {...link} />
  return (
    <>
      <PictureButtonSlot.Provider value={slot}>
        <LinkTarget {...link} />
      </PictureButtonSlot.Provider>
      <span ref={setSlot} />
    </>
  )
}

function openFileTitle({ path, range }: FileMentionRef): string {
  if (path.endsWith('/')) return `open ${path} in the IDE`
  const lines = !range
    ? ''
    : range.to === range.from
      ? `:${range.from}`
      : `:${range.from}-${range.to}`
  return `open ${path}${lines} in the IDE (current file on disk)`
}

/** A footnote, its way back, or a heading: a place in this text, not a page. */
function goToPlaceInText(event: MouseEvent<HTMLAnchorElement>) {
  if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return
  event.preventDefault()
  const link = event.currentTarget
  const target = fragmentTarget(link, link.getAttribute('href') ?? '')
  if (!target) return
  // The keyboard and a screen reader go on from there too.
  if (target.tabIndex < 0) target.tabIndex = -1
  target.focus({ preventScroll: true })
  target.scrollIntoView({ block: 'center' })
}

/** Route local file destinations to the originating chat's IDE and storage
    references to Storage; preserve ordinary web links. */
function LinkTarget({
  href,
  className,
  dir,
  children,
  title,
  'data-reference': reference,
  ...rest
}: ComponentPropsWithoutRef<'a'> & { 'data-reference'?: string }) {
  const openFile = useOpenMessageFile()
  const picture = useContext(PictureButtonSlot) !== undefined
  const item = useItemLink(picture ? undefined : href)
  // An empty address, or one the console doesn't open (`obsidian://…`, see
  // `urlTransform`): as a link it would open this page a second time.
  if (!href) return <span className={className} dir={dir}>{children}</span>
  const storage = parseStorageLink(href)
  if (storage) {
    return (
      <StorageLinkButton
        link={storage}
        href={href}
        look="link"
        className={className}
        dir={dir}
      >
        {children}
      </StorageLinkButton>
    )
  }
  const chat = chatFromLink(href)
  if (chat) {
    return (
      <InsideLink.Provider value={true}>
        <ChatAddress
          href={href}
          chat={chat}
          className={cn(linkClassName, className)}
        >
          {children}
        </ChatAddress>
      </InsideLink.Provider>
    )
  }
  const ref = parseMarkdownFileLink(href) ?? parseMarkdownFolderLink(href)
  const problem = markdownFileLinkError(href)
  if (openFile && (ref || problem)) {
    return (
      <FileReferenceButton
        reference={ref}
        problem={problem}
        href={href}
        look="link"
        className={className}
        dir={dir}
        title={ref ? openFileTitle(ref) : (problem ?? '')}
      >
        {children}
      </FileReferenceButton>
    )
  }
  if (href?.startsWith('#')) {
    return (
      <a
        href={href}
        className={cn(linkClassName, className)}
        dir={dir}
        title={title}
        {...rest}
        onClick={goToPlaceInText}
      >
        {children}
      </a>
    )
  }
  return (
    <WebAnchor
      href={href}
      className={cn(linkClassName, className)}
      dir={dir}
      {...rest}
      arrow={reference === undefined}
      title={[title, item.description].filter(Boolean).join(', ') || undefined}
    >
      {item.mark}
      <InsideLink.Provider value={true}>{children}</InsideLink.Provider>
      {item.checks}
    </WebAnchor>
  )
}

/**
 * Whether links to pull requests and issues open in the console. Not on the
 * page of one: another would take its place, with no way back.
 */
export const OpensItems = createContext(true)

/** The click of a link that may lead to one; a modifier is the browser's. */
function useItemClick(href: string | undefined) {
  const isItem = useContext(OpensItems) && !!href && mayBeItem(href)
  useNeedsOpener(isItem)
  const onOpened = useContext(WhenItemOpens)
  return isItem
    ? (event: MouseEvent) => {
        const { metaKey, ctrlKey, shiftKey, altKey } = event
        if (metaKey || ctrlKey || shiftKey || altKey) return
        if (!openItemHere(href)) return
        event.preventDefault()
        onOpened()
      }
    : undefined
}

/** A link that leaves the chat, in the browser the click and the settings say. */
function WebAnchor({
  href,
  className,
  title,
  children,
  arrow = true,
  ...rest
}: ComponentPropsWithoutRef<'a'> & { arrow?: boolean }) {
  const { handlers, menu } = useWebLink(href ?? '')
  const openItem = useItemClick(href)
  return (
    <>
      <a
        href={href}
        className={className}
        title={title}
        target="_blank"
        rel="noopener noreferrer"
        {...rest}
        {...handlers}
        onClick={(event) => {
          openItem?.(event)
          handlers.onClick(event)
        }}
      >
        {children}
        {arrow ? (
          <ArrowUpRight aria-hidden className="chat-link-arrow size-4" />
        ) : null}
      </a>
      {menu}
    </>
  )
}

const NOTES = {
  note: { label: 'Note', Icon: Info, color: 'text-accent-ink' },
  tip: { label: 'Tip', Icon: Sparkles, color: 'text-ok-strong' },
  important: { label: 'Important', Icon: Flag, color: 'text-skill' },
  warning: { label: 'Warning', Icon: TriangleAlert, color: 'text-warn-strong' },
  caution: { label: 'Caution', Icon: CircleAlert, color: 'text-alert-strong' },
}

/** One of GitHub's notes: its name in colour, then its text as any other. */
function Note({ kind, children }: { kind: NoteKind; children: ReactNode }) {
  const { label, Icon, color } = NOTES[kind]
  return (
    // The kind is there for a copy, which has to write the marker again.
    <div role="note" data-markdown-note={kind} className="relative my-3 pl-4">
      <span
        aria-hidden
        className={cn('absolute inset-y-0 left-0 w-0.5 bg-current', color)}
      />
      <p
        data-markdown-note-title=""
        className={cn(
          'mb-1 flex items-center gap-1.5 font-mono text-sm font-medium',
          color,
        )}
      >
        <Icon aria-hidden className="size-4 shrink-0" />
        {label}
      </p>
      {children}
    </div>
  )
}

export const INLINE_CODE_CLASS =
  'font-code text-xs rounded-md border border-border bg-paper-2 text-ink px-1 py-0.5'

/** A file's language mark (Material, as the IDE tree draws it), 16px. */
function InlineFileMark({ icon }: { icon: string }) {
  const svg = inlineFileIconSvg(icon)
  if (!svg) return null
  return (
    <svg
      aria-hidden="true"
      viewBox={svg.viewBox}
      // Intrinsic size: worker pages render this Markdown outside `.chat-prose`,
      // where the sizing rule doesn't reach and the svg would fill the column.
      width={16}
      height={16}
      className="chat-inline-file-mark inline-block size-4 shrink-0"
      // Generated from the bundled Material set, never from message content.
      // biome-ignore lint/security/noDangerouslySetInnerHtml: static, generated icon markup
      dangerouslySetInnerHTML={{ __html: svg.body }}
    />
  )
}

/**
 * Inline code that is more than code: a bare web address becomes a link; an
 * `iii://storage/…` reference opens in Storage; a file name gets its language
 * mark, and opens in the IDE when the chat has one (like a markdown file link).
 */
function InlineCode({
  text,
  className,
  children,
  rest,
}: {
  text: string | null
  className?: string
  children: ReactNode
  rest: ComponentPropsWithoutRef<'code'>
}) {
  const openFile = useOpenMessageFile()
  const insideLink = useContext(InsideLink)
  const kind = text === null ? { kind: 'code' as const } : inlineCodeKind(text)
  const item = useItemLink(kind.kind === 'url' ? kind.href : undefined)
  const storage =
    text !== null && !insideLink && STORAGE_TOKEN_RE.test(text)
      ? parseStorageLink(text)
      : null
  if (storage) {
    return (
      <StorageLinkButton link={storage} look="inline-file">
        <code className={cn(INLINE_CODE_CLASS, className)} {...rest}>
          {children}
        </code>
      </StorageLinkButton>
    )
  }
  if (kind.kind === 'url' && !insideLink) {
    const chat = chatFromLink(kind.href)
    if (chat) {
      return (
        <ChatAddress href={kind.href} chat={chat} className={linkClassName}>
          {text}
        </ChatAddress>
      )
    }
    return (
      <WebAnchor
        href={kind.href}
        title={item.description ?? `open ${kind.href}`}
        className="chat-inline-code-link"
        data-markdown-href=""
      >
        {item.mark}
        <code className={cn(INLINE_CODE_CLASS, className)} {...rest}>
          {children}
        </code>
        {item.checks}
      </WebAnchor>
    )
  }
  if (kind.kind === 'folder' || kind.kind === 'file') {
    const code = (
      <code
        // Laid out here, not in `.chat-prose`: worker pages (skill reader,
        // previews) render this outside chat, where preflight's block svg
        // would drop the mark onto a line of its own and split the chip.
        className={cn(
          INLINE_CODE_CLASS,
          'chat-inline-file inline-flex max-w-full items-center gap-1 align-[-3px] wrap-anywhere',
          className,
        )}
        {...rest}
      >
        {kind.kind === 'folder' ? (
          <FolderGlyph />
        ) : (
          <InlineFileMark icon={kind.icon} />
        )}
        {children}
      </code>
    )
    const ref = !text
      ? null
      : kind.kind === 'folder'
        ? parseMarkdownFolderLink(text)
        : parseMarkdownFileLink(text)
    if (openFile && ref && !insideLink) {
      return (
        <FileReferenceButton
          reference={ref}
          look="inline-file"
          title={openFileTitle(ref)}
        >
          {code}
        </FileReferenceButton>
      )
    }
    return code
  }
  return (
    <code className={cn(INLINE_CODE_CLASS, className)} {...rest}>
      {children}
    </code>
  )
}

/** The values above a skill or a prompt are for a program; drawn, they'd be a
    line and a heading. */
const withoutFrontmatter = (source: string) =>
  source.replace(/^---\r?\n(?=[\w-]+[ \t]*:)[\s\S]*?\n---[ \t]*(?:\r?\n|$)/, '')

/** A README, a prompt or a pull request's text that a reply hands over: its
    source, and an eye that shows it as the finished text once the reply is
    written. */
function MarkdownFence({
  source,
  language,
  title,
}: {
  source: string
  language: string
  title: string | null
}) {
  const streaming = useContext(MermaidStreamingContext)
  return (
    <CodeBlock
      code={source}
      language={language}
      file={title ? <FenceFile title={title} /> : undefined}
      result={
        streaming ? undefined : (
          <Markdown>{withoutFrontmatter(source)}</Markdown>
        )
      }
    />
  )
}

/** The file a code block is from, over the code: a click opens it. */
function FenceFile({ title }: { title: string }) {
  const openFile = useOpenMessageFile()
  const icon = inlineFileIcon(title.replace(LINES, ''))
  const ref = parseMarkdownFileLink(title)
  // Too long for the head: the folders are cut, not the file's own name.
  const base = title.slice(title.lastIndexOf('/') + 1)
  const folders = title.slice(0, title.length - base.length)
  const name = (
    <>
      {icon ? <InlineFileMark icon={icon} /> : null}
      <span className="flex min-w-0">
        <span className="truncate">{folders}</span>
        <span className="shrink-0">{base}</span>
      </span>
    </>
  )
  if (!openFile || !ref) return <span title={title}>{name}</span>
  return (
    <FileReferenceButton
      reference={ref}
      look="code-head"
      title={`open ${title} in the IDE (current file on disk)`}
    >
      {name}
    </FileReferenceButton>
  )
}

/** A path with a line in running text: its short name, opening the file. */
function ProsePathLink({ text }: { text: string }) {
  const filesOpen = useContext(FilesOpenContext)
  const ref = findProsePaths(text)[0]?.ref
  if (!filesOpen || !ref) return text
  return (
    <FileReferenceButton
      reference={ref}
      look="link"
      title={`open ${text} in the IDE (current file on disk)`}
    >
      {shortPathLabel(ref)}
    </FileReferenceButton>
  )
}

/** A browser marks one word, and ends at a dot, a space or a hyphen: a command
    or a branch is wanted whole. In a link or a button a click does its own. */
function markAll(event: MouseEvent<HTMLElement>) {
  if (event.currentTarget.closest('a, button')) return
  document.getSelection()?.selectAllChildren(event.currentTarget)
}

/** Make transcript file and folder mentions actionable. */
function MarkdownFileMention({ path, range }: FileMentionRef) {
  const openFile = useOpenMessageFile()
  const pill = <FileMentionPill path={path} range={range} />
  if (!openFile) return pill
  return (
    <FileReferenceButton
      reference={{ path, range, inFolder: true }}
      look="mention"
      title={openFileTitle({ path, range })}
    >
      {pill}
    </FileReferenceButton>
  )
}

/** `/a/b/shot.png` → `shot.png`; a URL keeps its last path segment. */
export function imageFileName(src: string | undefined, alt: string): string {
  if (!src) return alt || 'image'
  const withoutQuery = src.split(/[?#]/)[0]
  const last = withoutQuery.split('/').filter(Boolean).pop()
  try {
    return last ? decodeURIComponent(last) : alt || 'image'
  } catch {
    return last ?? alt ?? 'image'
  }
}

/** A source the browser can fetch on its own; a bare local path cannot be. */
function isFetchableImage(src: string | undefined): boolean {
  return (
    !!src &&
    /^(https?:|data:|blob:|\/[^/]|\.\.?\/|[^/:]+\/)/.test(src) &&
    !/^\/Users\/|^\/home\/|^[A-Za-z]:\\/.test(src)
  )
}

/** Keep the keyboard where the person tapped: the button and the picture
    replace each other. */
function takeFocus(node: HTMLElement | null) {
  if (document.activeElement === document.body) {
    node?.focus({ preventScroll: true })
  }
}

/**
 * An image in a reply. A fetchable source renders inline; anything the
 * browser cannot load (a path on the machine, a missing file) becomes a
 * file chip naming the image, with the picture itself in a hover card
 * when it turns out to load after all. In a chat, the chip of a file on the
 * machine opens it, and has a file link's menu. No broken-image glyphs either
 * way.
 *
 * A picture from another origin is held: fetching it would hand its host
 * whatever the text put in the address, so it is a chip that names the host
 * until the person asks for it. The answer is for this address only, and is
 * asked for once the reply is written: until then the address can still grow.
 */
function MarkdownImage({
  src,
  alt,
  title,
}: {
  src?: string
  alt: string
  title?: string
}) {
  const [failed, setFailed] = useState(false)
  const [previewFailed, setPreviewFailed] = useState(false)
  const freeEscape = useFreeEscape()
  const [asked, setAsked] = useState<string>()
  const [refused, setRefused] = useState<string>()
  const slot = useContext(PictureButtonSlot)
  const writing = useContext(MermaidStreamingContext)
  const openFile = useOpenMessageFile()
  const name = imageFileName(src, alt)
  const host = src ? remotePictureHost(src) : null
  if (src && host !== null && asked === src) {
    return (
      <InlinePicture
        key={src}
        src={src}
        alt={alt}
        title={title}
        tabIndex={-1}
        ref={takeFocus}
        onBroken={() => {
          setAsked(undefined)
          setRefused(src)
        }}
      />
    )
  }
  if (src && host === null && isFetchableImage(src) && !failed) {
    return (
      <InlinePicture
        key={src}
        src={src}
        alt={alt}
        title={title}
        loading="lazy"
        onBroken={() => setFailed(true)}
      />
    )
  }
  const from =
    host === null
      ? null
      : refused === src
        ? `can't load from ${host}`
        : `from ${host}`
  const chip = (
    // An image that is not drawn inline is still an image to a screen
    // reader: named by its alt text (else its file name).
    <span
      className={cn('chat-prose-image-chip', from && 'flex-wrap')}
      data-image-chip=""
      data-markdown-copy={pictureMarkdown(alt, src ?? '')}
      data-copy-text={alt || name}
      role="img"
      aria-label={from ? `${alt || name}, ${from}` : alt || name}
      // Its own address when it is held, not what the text calls it.
      title={(from ? src : title) ?? src ?? name}
    >
      <ImageIcon aria-hidden className="size-4 shrink-0 text-ink-faint" />
      <span dir="ltr" className="chat-prose-image-chip__name">
        {name}
      </span>
      {alt && alt !== name ? (
        <span dir="auto" className="chat-prose-image-chip__alt">
          {alt}
        </span>
      ) : null}
      {from ? (
        <span dir="ltr" className="chat-prose-image-chip__host">
          {from}
        </span>
      ) : null}
    </span>
  )
  if (from) {
    const button = (
      <Button
        variant="secondary"
        size="xs"
        className="ms-1.5 h-auto min-h-control-xs max-w-full whitespace-normal wrap-anywhere align-middle"
        aria-label={`Show picture: ${alt || name}, ${from}`}
        ref={refused === src ? takeFocus : undefined}
        data-find-skip=""
        onClick={(event) => {
          // Through the portal it would reach the link this picture is in.
          event.stopPropagation()
          setAsked(src)
        }}
      >
        {/* After a link, which can hold several, it says which one. */}
        {slot === undefined ? 'Show picture' : `Show picture ${from}`}
      </Button>
    )
    return (
      <>
        {chip}
        {writing
          ? null
          : slot === undefined
            ? button
            : slot && createPortal(button, slot)}
      </>
    )
  }
  if (!src) return chip
  const file =
    openFile && slot === undefined ? parseMarkdownFileLink(src) : null
  if (file) {
    return (
      <FileReferenceButton
        reference={file}
        look="mention"
        className="max-w-full"
        title={`open ${file.path} in the IDE (current file on disk)`}
      >
        {chip}
      </FileReferenceButton>
    )
  }
  return (
    <PreviewCard.Root {...freeEscape}>
      <PreviewCard.Trigger
        render={<span />}
        className="chat-prose-image-chip-trigger"
      >
        {chip}
      </PreviewCard.Trigger>
      <PreviewCard.Portal>
        <PreviewCard.Positioner side="top" sideOffset={8} className="z-50">
          <PreviewCard.Popup
            className={cn(
              NEUTRAL_SURFACE,
              'chat-prose-image-preview rounded-lg bg-popover p-1.5 font-inter text-popover-foreground shadow-md ring-1 ring-popover-edge',
            )}
          >
            {previewFailed ? (
              <span className="chat-prose-image-preview__missing">
                <ImageOff aria-hidden className="size-4 shrink-0" />
                No preview for {name}
              </span>
            ) : (
              <img
                className="chat-prose-image-preview__img"
                src={src}
                alt={alt}
                onError={() => setPreviewFailed(true)}
              />
            )}
          </PreviewCard.Popup>
        </PreviewCard.Positioner>
      </PreviewCard.Portal>
    </PreviewCard.Root>
  )
}

/* Chat table cells wrap their text (the shared cells are `whitespace-nowrap`)
   inside a box as wide as the content, up to 32ch. That box is the column's
   floor: short columns stay tight, a long one wraps at a readable width, and
   a table whose floors outgrow the message scrolls instead of squeezing every
   column to a word per line. A cell's direction goes on that box, so the
   column keeps its edge. `break-words` splits a token longer than the box
   (a URL); `inline-block` keeps the cell's GFM alignment. */
const MARKDOWN_CELL_CLASS = 'whitespace-normal'
const MARKDOWN_CELL_CONTENT_CLASS =
  'inline-block w-max max-w-[32ch] align-top break-words'

/** The text a mention's marker span carries (see `splitMention`). */
const mentionPayload = (children: ReactNode): string => {
  const text = Array.isArray(children) ? children[0] : children
  return typeof text === 'string' ? text : ''
}

/**
 * The level of the heading this Markdown stands under, for a screen reader: in
 * a chat every message has one, and the headings inside it come below that.
 * What is drawn stays the same.
 */
export const HeadingAbove = createContext(0)

function heading(level: 1 | 2 | 3 | 4 | 5 | 6, look?: string) {
  const Tag = `h${level}` as const
  return function Heading({
    className,
    node: _,
    ...rest
  }: ComponentPropsWithoutRef<'h1'> & { node?: unknown }) {
    const above = useContext(HeadingAbove)
    return (
      <Tag
        aria-level={above ? Math.min(above + level, 6) : undefined}
        className={cn(look, className) || undefined}
        {...rest}
      />
    )
  }
}

export const markdownComponents: Components = {
  h1: heading(
    1,
    'chat-prose-h1 font-mono text-lg font-medium tracking-[-0.02em] text-ink mt-6 mb-3 first:mt-0',
  ),
  h2: heading(
    2,
    'chat-prose-h2 font-mono text-base font-semibold tracking-[-0.01em] text-ink mt-6 mb-2 first:mt-0',
  ),
  h3: heading(
    3,
    'chat-prose-h3 font-mono text-sm font-semibold text-ink mt-5 mb-2 first:mt-0',
  ),
  h4: heading(
    4,
    'chat-prose-h4 font-mono text-body font-semibold text-ink-faint mt-4 mb-2 first:mt-0',
  ),
  h5: heading(5),
  h6: heading(6),
  p: ({ className, ...rest }) => (
    <p
      className={cn(
        'font-mono text-sm leading-[1.7] text-ink my-3 first:mt-0 last:mb-0',
        className,
      )}
      {...rest}
    />
  ),
  ul: ({ className, ...rest }) => (
    <ul
      className={cn(
        'font-mono text-sm leading-[1.7] text-ink my-3 ps-5 list-disc marker:text-ink-faint',
        className,
      )}
      {...rest}
    />
  ),
  ol: ({ className, ...rest }) => (
    <ol
      className={cn(
        'font-mono text-sm leading-[1.7] text-ink my-3 ps-5 list-decimal marker:text-ink-faint tabular-nums',
        className,
      )}
      {...rest}
    />
  ),
  li: ({ className, ...rest }) => (
    <li className={cn('my-1', className)} {...rest} />
  ),
  blockquote: ({ className, node: _, ...rest }) => {
    const kind = (rest as { 'data-note'?: NoteKind })['data-note']
    if (kind) return <Note kind={kind}>{rest.children}</Note>
    return (
      <blockquote
        className={cn(
          'chat-prose-quote border-s-2 border-edge ps-4 my-3 text-ink-faint',
          className,
        )}
        {...rest}
      />
    )
  },
  hr: ({ className, ...rest }) => (
    <hr
      className={cn('my-6 border-0 border-t border-edge', className)}
      {...rest}
    />
  ),
  a: MarkdownLink,
  img: ({ src, alt, title }) => (
    <MarkdownImage
      src={typeof src === 'string' ? src : undefined}
      alt={typeof alt === 'string' ? alt : ''}
      title={typeof title === 'string' ? title : undefined}
    />
  ),
  strong: ({ className, ...rest }) => (
    <strong className={cn('font-semibold text-ink', className)} {...rest} />
  ),
  em: ({ className, ...rest }) => (
    <em className={cn('italic text-ink', className)} {...rest} />
  ),
  b: ({ children }) => <b className="font-semibold text-ink">{children}</b>,
  mark: ({ children }) => (
    <mark className="rounded-xs bg-warn/20 px-0.5 text-ink">{children}</mark>
  ),
  kbd: ({ children }) => <Kbd className="select-text">{children}</Kbd>,
  details: ({ open, children }) => (
    <details open={open} className="iii-details my-3 text-sm text-ink">
      {children}
    </details>
  ),
  summary: ({ children }) => (
    <summary className="flex w-fit items-center gap-1.5 rounded-xs font-medium">
      <ChevronRight
        aria-hidden
        className="iii-chev size-4 shrink-0 text-ink-faint"
      />
      <span>{children}</span>
    </summary>
  ),
  code: ({ node, className, children, ...rest }) => {
    const formula = drawFormula(node)
    if (formula) return formula
    /* react-markdown v9+: inline vs block is distinguished by parent (pre) -
 inline if no surrounding pre is present. We rely on the `pre` renderer
 to drop the wrapper styling on block code, and style inline here. */
    const isBlock = typeof className === 'string' && /language-/.test(className)
    if (isBlock) {
      return (
        <code className={cn('font-code', className)} {...rest}>
          {children}
        </code>
      )
    }
    const text =
      typeof children === 'string'
        ? children
        : Array.isArray(children) &&
            children.every((c) => typeof c === 'string')
          ? children.join('')
          : null
    return (
      <InlineCode
        text={text}
        className={className}
        rest={{ ...rest, onDoubleClick: markAll }}
      >
        {children}
      </InlineCode>
    )
  },
  pre: ({ node, className, children, ...rest }) => {
    const fence = codeFence(node)
    if (fence) {
      const codeChild = node?.children?.[0]
      const formula =
        codeChild?.type === 'element' ? drawFormula(codeChild) : null
      if (formula) return formula
      const { source, language } = fence
      if (language === 'mermaid') {
        return <MermaidDiagram source={source} />
      }
      const title = fenceTitle(
        (codeChild?.data as { meta?: unknown } | undefined)?.meta,
      )
      if (language === 'md' || language === 'markdown') {
        return (
          <MarkdownFence source={source} language={language} title={title} />
        )
      }
      return (
        <CodeBlock
          code={source}
          language={language}
          file={title ? <FenceFile title={title} /> : undefined}
        />
      )
    }
    return (
      <pre
        dir="ltr"
        className={cn(
          'rounded-lg border border-border bg-bg overflow-x-auto px-5 py-4 my-4 font-code text-xs leading-[1.55] text-ink',
          className,
        )}
        {...rest}
      >
        {children}
      </pre>
    )
  },
  span: ({ className, children, ...rest }) => {
    const cls = typeof className === 'string' ? className : ''
    const classes = cls.split(/\s+/)
    if (classes.includes(CHIP_MARK_CLASS)) {
      return <PlacedChip index={Number(children)} />
    }
    if (classes.includes('worker-mention')) {
      const data = rest as Record<string, unknown>
      const name = data['data-mention-name']
      const id = data['data-mention-id']
      if (typeof name === 'string' && typeof id === 'string') {
        return (
          <span className="contents" data-find-skip="" data-markdown-copy={mentionPayload(children)}>
            <WorkerMentionPill name={name} id={id} openOnClick />
          </span>
        )
      }
    }
    if (classes.includes('prose-path')) return <ProsePathLink text={mentionPayload(children)} />
    if (classes.includes('secret-mention')) {
      const name = mentionPayload(children)
      return (
        <span className="contents" data-find-skip="" data-markdown-copy={name} data-copy-text={name}>
          <SecretPill name={name} />
        </span>
      )
    }
    if (classes.includes('fn-mention')) {
      const id = mentionPayload(children)
      return (
        <span className="contents" data-find-skip="" data-markdown-copy={`@fn(${id})`} data-copy-text={id}>
          <FunctionMentionPill functionId={id} />
        </span>
      )
    }
    if (classes.includes('skill-mention')) {
      const id = mentionPayload(children)
      const command = `${SKILL_PREFIX}${id}`
      return (
        <span className="contents" data-find-skip="" data-markdown-copy={command} data-copy-text={`/${id}`}>
          <SlashCommandPill command={command} />
        </span>
      )
    }
    if (classes.includes('file-mention')) {
      const file = mentionPayload(children)
      const ref = parseFileMentionInner(file)
      return (
        <span className="contents" data-find-skip="" data-markdown-copy={`#file(${file})`} data-copy-text={file}>
          <MarkdownFileMention path={ref.path} range={ref.range} />
        </span>
      )
    }
    return (
      <span className={className} {...rest}>
        {children}
      </span>
    )
  },
  table: ({ node: _node, ...rest }) => <MarkdownTable {...rest} />,
  thead: ({ className, ...rest }) => (
    <TableHeader className={className} {...rest} />
  ),
  tbody: ({ className, ...rest }) => (
    <TableBody className={className} {...rest} />
  ),
  tfoot: ({ className, ...rest }) => (
    <TableFooter className={className} {...rest} />
  ),
  tr: ({ className, ...rest }) => <TableRow className={className} {...rest} />,
  th: ({ className, dir, children, ...rest }) => (
    <TableHead className={cn(MARKDOWN_CELL_CLASS, className)} {...rest}>
      <span dir={dir} className={MARKDOWN_CELL_CONTENT_CLASS}>
        {children}
      </span>
    </TableHead>
  ),
  td: ({ className, dir, children, ...rest }) => (
    <TableCell className={cn(MARKDOWN_CELL_CLASS, className)} {...rest}>
      <span dir={dir} className={MARKDOWN_CELL_CONTENT_CLASS}>
        {children}
      </span>
    </TableCell>
  ),
  caption: ({ className, ref: _ref, ...rest }) => (
    <TableCaption className={className} {...rest} />
  ),
}

/* react-markdown keeps http(s), mailto, irc and xmpp hrefs only. A local
   file reference and an `iii://storage/…` reference the console can open
   keep theirs too; any other scheme is still dropped. */
const urlTransform: UrlTransform = (url, key) =>
  key === 'href' &&
  (parseStorageLink(url) ||
    parseMarkdownFileLink(url) ||
    parseMarkdownFolderLink(url) ||
    markdownFileLinkError(url))
    ? url
    : defaultUrlTransform(url)
/**
 * Keep the numbers an ordered list was written with. CommonMark only keeps
 * the first item's number and counts on from it, so "3." then "6." came out
 * as 3 and 4. Each item gets the `value` its source line starts with; the
 * browser shows it and counts on from it, as a numbered list should.
 */
function remarkListValues() {
  return (tree: { children?: unknown[] }, file: { value?: unknown }) => {
    const source = typeof file.value === 'string' ? file.value : ''
    const walk = (node: Record<string, unknown>) => {
      if (
        node.type === 'list' &&
        node.ordered === true &&
        Array.isArray(node.children)
      ) {
        for (const item of node.children as Record<string, unknown>[]) {
          const start = (
            item.position as { start?: { offset?: number } } | undefined
          )?.start?.offset
          if (typeof start !== 'number') continue
          const match = /^\s*(\d{1,9})[.)]/.exec(
            source.slice(start, start + 16),
          )
          if (!match) continue
          const data = (item.data ?? {}) as Record<string, unknown>
          const props = (data.hProperties ?? {}) as Record<string, unknown>
          item.data = {
            ...data,
            hProperties: { ...props, value: Number(match[1]) },
          }
        }
      }
      if (Array.isArray(node.children)) {
        for (const child of node.children)
          walk(child as Record<string, unknown>)
      }
    }
    walk(tree as Record<string, unknown>)
  }
}

export const remarkPlugins = [remarkGfm, remarkListValues, remarkNotes]
// Tags first: they become elements the others look at. Mentions before the
// direction: their tokens are not words to count.
const rehypePlugins = [
  rehypeTags,
  rehypeHeadingIds,
  rehypeChipMarks,
  rehypeFnMention,
  rehypeTextDirection,
]
const writingRehypePlugins: Options['rehypePlugins'] = [
  rehypeTags,
  rehypeHeadingIds,
  rehypeChipMarks,
  [rehypeFnMention, { writing: true }],
  [rehypeTextDirection, { writing: true }],
]

const remarkPluginsWith = (
  math: MathChunk | null,
  writing = false,
): NonNullable<Options['remarkPlugins']> =>
  math ? [[math.remarkMath, { writing }], ...remarkPlugins] : remarkPlugins

/** Parsed replies kept between renders and mounts; the oldest leave first. */
const MAX_CACHED = 400
const parsed = new Map<string, ReactElement>()

/**
 * Parse once per text. Opening a long chat parsed every reply, and every
 * later update to the chat (a streamed token, a status change) parsed them
 * all again; the element tree for a given text never changes, so it is kept
 * and shared. A reply still streaming changes every token and is not kept:
 * `createStreamingMarkdown` reads that one. With `math` its formulas are read
 * too, and the text is kept apart from the same one without.
 * `more` reads something else in it, such as a service's own references; its
 * `key` keeps the same words apart.
 */
export function markdownTree(
  source: string,
  keep: boolean,
  math: MathChunk | null = null,
  more?: {
    key: string
    plugin: NonNullable<Options['remarkPlugins']>[number]
  } | null,
): ReactElement {
  const key = `${more ? `${more.key}\0` : ''}${math ? 'math' : 'text'}:${source}`
  const hit = parsed.get(key)
  if (hit) {
    // Refresh its place so the replies in view stay cached.
    parsed.delete(key)
    parsed.set(key, hit)
    return hit
  }
  const tree = renderMarkdownTree({
    children: source,
    urlTransform,
    remarkPlugins: more
      ? [...remarkPluginsWith(math), more.plugin]
      : remarkPluginsWith(math),
    rehypePlugins: keep ? rehypePlugins : writingRehypePlugins,
    components: markdownComponents,
  })
  if (keep) {
    parsed.set(key, tree)
    if (parsed.size > MAX_CACHED) {
      const oldest = parsed.keys().next().value
      if (oldest !== undefined) parsed.delete(oldest)
    }
  }
  return tree
}

/** A message's text as it is read, for `find-text`, without drawing it. */
export function markdownRuns(source: string): string[] {
  let runs: string[] = []
  renderMarkdownTree({
    children: source,
    urlTransform,
    remarkPlugins,
    rehypePlugins: [
      ...rehypePlugins,
      () => (tree: Root) => {
        runs = treeRuns(tree)
      },
    ],
    components: markdownComponents,
  })
  return runs
}

interface MarkdownNode {
  type: string
  children?: MarkdownNode[]
  position?: {
    start: { offset?: number; line: number }
    end: { offset?: number; line: number }
  }
}

/** `markdownTree` in pieces, with what `createStreamingMarkdown` asks for. */
export function parseMarkdownBlocks(
  source: string,
  math: MathChunk | null = null,
): ParsedMarkdown {
  const blocks: BlockRange[] = []
  let hasDefinition = false
  let heldFrom: number | undefined
  const visit = (node: MarkdownNode) => {
    if (node.type === 'definition' || node.type === 'footnoteDefinition') {
      hasDefinition = true
    }
    node.children?.forEach(visit)
  }
  const readBlocks = () => (tree: MarkdownNode) => {
    for (const { position } of tree.children ?? []) {
      const start = position?.start.offset
      const end = position?.end.offset
      if (start !== undefined && end !== undefined) blocks.push({ start, end })
    }
    heldFrom = math?.openMathAt(source, tree.children ?? [])
    visit(tree)
  }
  const tree = renderMarkdownTree({
    children: source,
    urlTransform,
    remarkPlugins: [...remarkPluginsWith(math, true), readBlocks],
    rehypePlugins: writingRehypePlugins,
    components: markdownComponents,
  }) as ReactElement<{ children?: ReactNode }>
  const { children } = tree.props
  const nodes = Array.isArray(children) ? children : children ? [children] : []
  return { nodes, blocks, hasDefinition, heldFrom }
}

/** The indexes of the chips `source` draws (see `chip-marks.ts`). */
export function chipsDrawnIn(source: string): Set<number> {
  const drawn = new Set<number>()
  if (!source.includes(OPEN)) return drawn
  const visit = (node: ReactNode): void => {
    if (Array.isArray(node)) {
      node.forEach(visit)
    } else if (
      isValidElement<{ className?: string; children?: ReactNode }>(node)
    ) {
      const { className, children } = node.props
      if (className === CHIP_MARK_CLASS) drawn.add(Number(children))
      else visit(children)
    }
  }
  visit(markdownTree(source, true))
  return drawn
}

/**
 * Where a text defines addresses for its links, `[x]: address "title"`, in its
 * order. They are drawn nowhere, though they can say anything.
 */
export function definitionsIn(source: string): [start: number, end: number][] {
  const found: [number, number][] = []
  const look = ({ type, position, children = [] }: MarkdownNode): void => {
    const start = position?.start.offset
    const end = position?.end.offset
    if (type === 'definition' && start !== undefined && end !== undefined)
      found.push([start, end])
    children.forEach(look)
  }
  renderMarkdownTree({
    children: source,
    urlTransform,
    remarkPlugins: [() => (root: MarkdownNode) => look(root), ...remarkPlugins],
  })
  return found
}

/**
 * Draws a text that never was Markdown, but comes as a tree: `root` is one of
 * mdast's. Its words stay as they are, nothing in them is read as Markdown.
 */
export const drawTree = (root: object): ReactElement =>
  renderMarkdownTree({
    children: '',
    urlTransform,
    remarkPlugins: [() => () => root as never],
    components: markdownComponents,
  })

/** Render sanitized Markdown, routing local references through the enclosing chat when available. */
export const Markdown = memo(function Markdown({
  children,
  className,
  streaming = false,
  formulas = false,
}: MarkdownProps) {
  const math = useMath(children, formulas)
  // Reading formulas starts over once, with the first one of a reply.
  const readStream = useMemo(
    () => createStreamingMarkdown((text) => parseMarkdownBlocks(text, math)),
    [math],
  )
  // Both hold the same keyed blocks, so a reply that finishes keeps the
  // elements it was written into.
  const tree = useMemo(
    () =>
      streaming ? readStream(children) : markdownTree(children, true, math),
    [children, streaming, readStream, math],
  )
  return (
    <MermaidStreamingContext.Provider value={streaming}>
      <div data-markdown="" className={cn('text-ink', className)}>
        {tree}
      </div>
    </MermaidStreamingContext.Provider>
  )
})
