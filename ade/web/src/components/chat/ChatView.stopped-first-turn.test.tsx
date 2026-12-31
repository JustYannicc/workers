import { renderToStaticMarkup } from 'react-dom/server'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ChatBackend } from '@/lib/backend'
import type { Conversation } from '@/types/chat'
import { ChatView } from './ChatView'
import type { ComposerSubmitPayload } from './composer/host'

/* iii's harness refuses `options.agent` once it holds a turn of the chat. A
   first turn that was stopped before its first word leaves no answer, so the
   page asks the harness. */

const statusCall = vi.hoisted(() => vi.fn())
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({ call: statusCall }),
}))
vi.mock('@/lib/conversations-context', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useConversationsCtxOptional: () => null,
}))
const composer = vi.hoisted(() => ({
  props: null as null | {
    onSubmit: (payload: ComposerSubmitPayload) => Promise<void>
  },
}))
vi.mock('./Composer', () => ({
  Composer: (props: NonNullable<typeof composer.props>) => {
    composer.props = props
    return <textarea />
  },
}))
const stream = vi.fn(async function* () {})
const stoppedChat: Conversation = {
  id: 's1',
  title: 'Stopped at once',
  model: 'ade::chosen',
  workingDir: '/ade/project',
  hydrated: true,
  started: true,
  agentProfile: { id: 'reviewer', name: 'Reviewer' },
  messages: [
    { id: 'e_idem_m1', role: 'user', content: 'Look at it', createdAt: 1 },
    {
      id: 'e_t1_stopped',
      role: 'system',
      kind: 'notice',
      content: 'stopped by user.',
      tone: 'info',
      createdAt: 2,
    },
  ],
  createdAt: 1,
  updatedAt: 2,
}

async function send(conversation: Conversation) {
  const noop = vi.fn()
  renderToStaticMarkup(
    <TooltipProvider>
      <ChatView
        conversation={conversation}
        backend={{ id: 'real', stream } as unknown as ChatBackend}
        modelOptions={[{ id: 'ade::chosen', label: 'Chosen ADE model' }]}
        catalogLoading={false}
        onUpdateModel={noop}
        onUpdateThinkingLevel={noop}
        onUpdateWorkingDir={noop}
        onAppendMessage={noop}
        onPatchMessage={noop}
        onCompactConversation={noop}
      />
    </TooltipProvider>,
  )
  await composer.props?.onSubmit({ text: 'Go on', attachments: [] })
}
const sentOptions = () =>
  (stream.mock.calls as unknown as [string, string, { agent?: string }][])[0][2]

beforeEach(() => {
  composer.props = null
  stream.mockClear()
  statusCall.mockReset().mockResolvedValue(null)
})
afterEach(() => vi.useRealTimers())

it('goes on without the agent once the harness holds the stopped turn', async () => {
  statusCall.mockResolvedValue({ turn_id: 't1' })
  await send(stoppedChat)
  expect(statusCall).toHaveBeenCalledWith(
    'harness::status',
    expect.objectContaining({ session_id: 's1' }),
  )
  expect(stream).toHaveBeenCalledTimes(1)
  expect(sentOptions().agent).toBeUndefined()
})

it('does so after going back to before the first message, too', async () => {
  statusCall.mockResolvedValue({ turn_id: 't1' })
  await send({ ...stoppedChat, messages: [] })
  expect(sentOptions().agent).toBeUndefined()
})

it('takes the chosen agent along when the stop came before any turn', async () => {
  await send(stoppedChat)
  expect(sentOptions().agent).toBe('reviewer')
})

it('sends as before when the harness does not say in time', async () => {
  vi.useFakeTimers()
  statusCall.mockReturnValue(new Promise(() => {}))
  const sending = send(stoppedChat)
  await vi.advanceTimersByTimeAsync(3_000)
  await sending
  expect(sentOptions().agent).toBe('reviewer')
})

it('asks nothing in a chat with an answer', async () => {
  await send({
    ...stoppedChat,
    messages: [
      { id: 'e_a1:0', role: 'assistant', content: 'Noted.', createdAt: 2 },
    ],
  })
  expect(statusCall).not.toHaveBeenCalledWith(
    'harness::status',
    expect.anything(),
  )
  expect(sentOptions().agent).toBeUndefined()
})
