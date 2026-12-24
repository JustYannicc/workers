import { Node } from '@tiptap/core'
import {
  type NodeViewProps,
  NodeViewWrapper,
  ReactNodeViewRenderer,
} from '@tiptap/react'
import { createContext, useContext } from 'react'
import {
  COMPOSER_TOKEN_NODE,
  type ComposerTokenKind,
} from '@/lib/composer-editor/tokens'
import {
  type FileMentionRef,
  parseFileMentionInner,
} from '@/lib/file-mention-token'
import { findMentions } from '@/lib/mentions/token'
import { cn } from '@/lib/utils'
import type { Attachment } from '@/types/chat'
import { AttachmentChip } from '../../AttachmentChip'
import { FileMentionPill } from '../../lexical/FileMentionNode'
import { FunctionMentionPill } from '../../lexical/FunctionMentionNode'
import { SlashCommandPill } from '../../lexical/SlashCommandNode'
import { WorkerMentionPill } from '../../mentions/WorkerMentionPill'

/** An attached file's chip. It has a place in the words but no text of its own. */
export const COMPOSER_ATTACHMENT_NODE = 'composer-attachment'

/** What the chips in the editor draw from and call. */
export interface ComposerChips {
  /** The attached files, in the composer's order. */
  attachments: readonly Attachment[]
  openFile?: (ref: FileMentionRef) => void
}

export const ComposerChipsContext = createContext<ComposerChips>({
  attachments: [],
})

function TokenPill({
  kind,
  source,
  selected,
}: {
  kind: ComposerTokenKind
  source: string
  selected: boolean
}) {
  const { openFile } = useContext(ComposerChipsContext)
  const inner = source.slice(source.indexOf('(') + 1, -1)
  if (kind === 'skill') {
    return <SlashCommandPill command={source} selected={selected} />
  }
  if (kind === 'function') {
    return <FunctionMentionPill functionId={inner} selected={selected} />
  }
  if (kind === 'file') {
    const { path, range } = parseFileMentionInner(inner)
    return (
      <FileMentionPill
        path={path}
        range={range}
        selected={selected}
        openable={Boolean(openFile) && !path.endsWith('/')}
      />
    )
  }
  const [mention] = findMentions(source)
  return mention ? (
    <WorkerMentionPill
      name={mention.name}
      id={mention.id}
      selected={selected}
    />
  ) : (
    source
  )
}

function TokenView({ node, selected }: NodeViewProps) {
  const { kind, source } = node.attrs as {
    kind: ComposerTokenKind
    source: string
  }
  return (
    <NodeViewWrapper as="span" className="inline">
      <TokenPill kind={kind} source={source} selected={selected} />
    </NodeViewWrapper>
  )
}

export const ComposerTokenNode = Node.create({
  name: COMPOSER_TOKEN_NODE,
  group: 'inline',
  inline: true,
  atom: true,
  selectable: true,
  addAttributes: () => ({ kind: { default: '' }, source: { default: '' } }),
  renderText: ({ node }) => String(node.attrs.source),
  renderHTML: ({ node }) => ['span', {}, String(node.attrs.source)],
  addNodeView: () => ReactNodeViewRenderer(TokenView),
})

function AttachmentView({ node, selected, deleteNode }: NodeViewProps) {
  const { attachments } = useContext(ComposerChipsContext)
  const attachment = attachments.find((entry) => entry.id === node.attrs.id)
  // A pasted chip is in the words before its file is back.
  if (!attachment) return <NodeViewWrapper as="span" />
  // A picture reads `Image #n`, by its place among the draft's pictures.
  const pictures = attachments.filter((entry) =>
    entry.type.startsWith('image/'),
  )
  const picture = pictures.indexOf(attachment)
  return (
    <NodeViewWrapper
      as="span"
      data-attachment-node={attachment.id}
      className="mx-0.5 my-0.5 inline-flex select-none align-middle"
    >
      <AttachmentChip
        attachment={attachment}
        appearance="composer"
        label={picture < 0 ? undefined : `Image #${picture + 1}`}
        onRemove={deleteNode}
        className={cn(selected && 'ring-ring/50')}
      />
    </NodeViewWrapper>
  )
}

export const ComposerAttachmentNode = Node.create({
  name: COMPOSER_ATTACHMENT_NODE,
  group: 'inline',
  inline: true,
  atom: true,
  selectable: true,
  addAttributes: () => ({ id: { default: '' } }),
  renderText: () => '',
  renderHTML: () => ['span', {}],
  addNodeView: () => ReactNodeViewRenderer(AttachmentView),
})
