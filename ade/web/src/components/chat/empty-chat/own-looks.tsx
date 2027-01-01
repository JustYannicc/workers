import { memo } from 'react'
import { emptyChats, OWN_EMPTY_CHAT } from '@/lib/empty-chat'
import type { EmptyChatProps } from '@/types/injectable-ui'

/** Nothing to start from but the person's own words. */
const OnlyTheQuestion = memo(function OnlyTheQuestion({
  place,
  Question,
}: EmptyChatProps) {
  return place === 'above' ? <Question /> : null
})

/** The console's own looks for an empty chat, offered as any other. */
emptyChats.offer({
  key: OWN_EMPTY_CHAT,
  title: "The ADE's own",
  description: 'A question, and what you can start with.',
  whole: true,
})
emptyChats.offer({
  key: 'ade:question',
  title: 'Only the question',
  description: 'No suggestions beside the message box.',
  Component: OnlyTheQuestion,
})
