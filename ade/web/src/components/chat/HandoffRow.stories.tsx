import type { Meta, StoryObj } from '@storybook/react-vite'
import { harnessEntry, parseHarnessCatalog } from '@/lib/harnesses'
import { entrySegments } from '@/lib/sessions/entry-mapper'
import { PendingHandoffRow } from './HandoffRow'
import { Message } from './Message'

const codex = {
  name: 'Codex',
  model: { id: 'gpt-6-astra', name: 'GPT-6 Astra' },
  account: 'Work',
}
const openCode = {
  name: 'OpenCode',
  model: { id: 'opencode/big-pickle', name: 'Big Pickle' },
}
const move = {
  from: 'acp-codex',
  to: 'acp-opencode',
  now: 'acp-opencode',
  old_agent: codex,
  new_agent: openCode,
}
const earlier = {
  messages: 42,
  calls: 76,
  left_out: 6,
  before_entry_id: 'e_1f',
}

const entries: Array<[string, Record<string, unknown>]> = [
  [
    'harness_switch',
    { ...move, state: 'handing_over', new_agent: { name: 'OpenCode' } },
  ],
  ['harness_switch', { ...move, state: 'done', earlier }],
  [
    'harness_switch',
    {
      ...move,
      state: 'failed',
      reason: 'OpenCode is signed out.',
      message:
        'Handing over from Codex to OpenCode failed: OpenCode is signed out. The chat is with OpenCode now, which gets the earlier messages with the next message.',
    },
  ],
  [
    'harness_switch_failed',
    {
      ...move,
      state: 'failed',
      now: 'acp-codex',
      reason:
        'Codex did not let go of this chat (it did not answer within 15 s).',
    },
  ],
  [
    'harness_switch',
    {
      ...move,
      from: 'iii',
      state: 'done',
      earlier,
      old_agent: {
        name: 'iii',
        model: { id: 'claude-opus-5-6' },
        profile: 'Reviewer',
      },
      left_behind: ['profile', 'skills'],
      approvals_ended: true,
    },
  ],
  ['harness_switch', { from: 'acp-codex', to: 'acp-opencode' }],
]

function AllStates() {
  return (
    <div className="flex max-w-3xl flex-col gap-y-6 p-4">
      {entries.map(([custom_type, details], index) =>
        entrySegments({
          entry_id: `e_switch_${index}`,
          message: {
            role: 'custom',
            custom_type,
            content: [],
            details,
            timestamp: 0,
          },
        }).map((message) => (
          <Message key={message.id} message={message} sessionId="s-1" />
        )),
      )}
    </div>
  )
}

const meta: Meta<typeof AllStates> = {
  title: 'Chat/HandoffRow',
  component: AllStates,
}
export default meta

export const Every: StoryObj<typeof AllStates> = { name: 'every state' }

const catalog = parseHarnessCatalog({
  harnesses: [
    { id: 'iii', name: 'iii' },
    { id: 'acp-codex', name: 'Codex' },
    { id: 'acp-claude', name: 'Claude Code' },
  ],
})
const claude = harnessEntry(catalog, 'acp-claude')
const opus = { model: 'Opus 5.6' }
const stay = () => {}

export const Pending: StoryObj = {
  name: 'pending, until the next message',
  render: () => (
    <div className="flex max-w-3xl flex-col gap-y-6 p-4">
      <PendingHandoffRow
        source={harnessEntry(catalog, 'acp-codex')}
        target={claude}
        oldAgent={{ model: 'GPT-6 Astra' }}
        newAgent={opus}
        company="Anthropic"
        messages={42}
        onStay={stay}
      />
      <PendingHandoffRow
        source={harnessEntry(catalog, 'iii')}
        target={claude}
        oldAgent={{ model: 'Sonnet 5.6', profile: 'Reviewer' }}
        newAgent={opus}
        messages={1}
        leftBehind={['profile', 'skills']}
        onStay={stay}
      />
      {/* Not counted, and the button waits for a call that runs. */}
      <PendingHandoffRow
        source={harnessEntry(catalog, 'acp-codex')}
        target={claude}
        oldAgent={{}}
        newAgent={{}}
      />
      <div className="max-w-72">
        <PendingHandoffRow
          source={harnessEntry(catalog, 'iii')}
          target={harnessEntry(catalog, 'acp-an-agent-with-a-very-long-name')}
          oldAgent={{ model: 'Sonnet 5.6' }}
          newAgent={{
            modelId:
              'some-provider/a-model-with-a-name-that-never-seems-to-end',
          }}
          messages={12_345}
          onStay={stay}
        />
      </div>
    </div>
  ),
}
