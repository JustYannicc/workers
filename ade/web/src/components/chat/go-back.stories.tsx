import type { Meta, StoryObj } from '@storybook/react-vite'
import type { ChatBackend } from '@/lib/backend'
import type { LeftFiles } from '@/lib/backend/take-back'
import type { UserMessage } from '@/types/chat'
import { EditFromHere, GoBackContext, useGoBack } from './go-back'

const MESSAGE: UserMessage = {
  id: 'e_idem_1',
  role: 'user',
  content: 'Make the header blue and drop the old banner',
  createdAt: 1,
}

const LEFT: LeftFiles = {
  turnIds: ['t_1', 't_2'],
  beganBefore: false,
  older: false,
  files: [
    {
      path: '/home/dev/shop/src/Header.tsx',
      action: 'restore',
      maybe_yours: true,
    },
    { path: '/home/dev/shop/src/OldBanner.tsx', action: 'restore' },
    { path: '/home/dev/shop/src/header.css', action: 'remove' },
    {
      path: '/home/dev/shop/README.md',
      action: 'leave',
      reason: 'changed_since',
    },
  ],
}

function Demo({ left }: { left: LeftFiles }) {
  const { value, dialog } = useGoBack({
    backend: {
      goBack: async () => ({ status: 'went' }),
      leftFiles: async () => left,
      takeBackFiles: async () => left.files,
    } as unknown as ChatBackend,
    sessionId: 's1',
    able: true,
    files: true,
    root: '/home/dev/shop',
    working: false,
    waiting: false,
    messages: [MESSAGE],
    onEdit: () => {},
    onNotice: () => {},
  })
  return (
    <GoBackContext.Provider value={value}>
      <div className="flex items-center gap-3 text-sm">
        {MESSAGE.content}
        <EditFromHere message={MESSAGE} />
      </div>
      {dialog}
    </GoBackContext.Provider>
  )
}

const meta = {
  title: 'Chat/Edit from here',
  component: Demo,
  parameters: { layout: 'padded' },
} satisfies Meta<typeof Demo>

export default meta
type Story = StoryObj<typeof meta>

/** Press the pencil: the dialog lists what each file would become. */
export const WithFiles: Story = { args: { left: LEFT } }

/** Nothing changed a file: only "Go back". */
export const NoFiles: Story = {
  args: {
    left: { turnIds: ['t_1'], files: [], beganBefore: false, older: false },
  },
}
