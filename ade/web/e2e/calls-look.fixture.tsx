import { publishDateTimeFormat } from '@iii-dev/console-ui/format'
import { createRoot } from 'react-dom/client'
import { MessageList } from '../src/components/chat/MessageList'
import { TooltipProvider } from '../src/components/shadcn/tooltip'
import { applyThemePreference } from '../src/hooks/use-theme'
import { chatCalls } from '../src/lib/chat-calls'
import type { FunctionCallMessage, Message } from '../src/types/chat'
import '../src/index.css'

const at = new Date(2026, 0, 2, 13, 4, 5).getTime()
let calls = 0
const call = (extra: Partial<FunctionCallMessage>): FunctionCallMessage => ({
  id: `call-${++calls}`,
  role: 'function-call',
  functionId: 'demo::list',
  input: { folder: 'src' },
  output: [1, 2, 3, 4],
  durationMs: 1200,
  createdAt: at + calls * 1000,
  ...extra,
})

const messages: Message[] = [
  { id: 'ask', role: 'user', content: 'Look at the docs', createdAt: at },
  call({ id: 'plain', description: 'List every file of the source folder' }),
  call({
    id: 'linked',
    functionId: 'web::fetch',
    input: { url: 'https://example.com/docs' },
    output: { status: 200, body: 'ok' },
  }),
  call({
    id: 'long',
    description: 'Count every line of every file in this folder',
    output: Array.from({ length: 1234 }, () => 1),
    durationMs: 125_000,
  }),
  call({
    id: 'failed',
    description: 'Write the report',
    output: { error: { kind: 'x', message: 'The disk is full' } },
  }),
  call({
    id: 'failed-id',
    functionId: 'demo::write',
    input: {},
    output: { error: { kind: 'x', message: 'Not allowed' } },
  }),
  ...Array.from({ length: 30 }, (_, n) =>
    call({ id: `more-${n}`, description: `Read part ${n + 1}` }),
  ),
  call({
    id: 'waits',
    description: 'Delete the folder',
    pendingApproval: true,
    output: undefined,
    durationMs: undefined,
  }),
]

Object.assign(window, {
  applyThemePreference,
  chooseCalls: chatCalls.choose,
  publishDateTimeFormat,
})
createRoot(document.getElementById('root') as HTMLElement).render(
  <TooltipProvider>
    <div className="conversation-surface h-screen bg-background text-foreground">
      <MessageList messages={messages} defaultOpenCalls={false} />
    </div>
  </TooltipProvider>,
)
