import { memo } from 'react'
import { BUBBLE_LOOK, messageLooks } from '@/lib/message-looks'
import type { MessageLookProps } from '@/types/injectable-ui'

/** Over the full width, with who wrote it in the margin. */
const Letter = memo(function Letter({ Body, Files, Foot }: MessageLookProps) {
  return (
    <div className="message-letter">
      <Body />
      <Files />
      <Foot />
    </div>
  )
})

/** No bubble, smaller words, and the row of buttons beside them. */
const Close = memo(function Close({ Body, Files, Foot }: MessageLookProps) {
  return (
    <div className="message-close">
      <div className="message-close-words">
        <Body />
        <Files />
      </div>
      <Foot />
    </div>
  )
})

/** The console's own looks for messages, offered as any other. */
messageLooks.offer({
  key: BUBBLE_LOOK,
  title: "The ADE's own",
  description: 'Your words in a bubble, the answer as plain text.',
  whole: true,
})
messageLooks.offer({
  key: 'ade:letter',
  title: 'As a letter',
  description: 'Over the full width, with who wrote it in the margin.',
  author: 'beside',
  Component: Letter,
})
messageLooks.offer({
  key: 'ade:close',
  title: 'Close together',
  description: 'No bubble and smaller words, for long chats.',
  author: 'above',
  Component: Close,
})
