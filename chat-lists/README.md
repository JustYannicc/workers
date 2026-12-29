# chat-lists

Choose how the ADE console lists your chats. **By what they do** groups
them under Needs you, Failed, Working, Done, Waiting and Earlier. Click a
heading to fold its chats away; this browser remembers it. **Only
titles** puts them in one list without headings. Both use the console's
usual chat rows and menus.

## Install

```bash
iii call compose::add worker=chat-lists
```

## Choose a list

1. Open **Settings** in the console and search for **Chat list**.
2. Choose **By what they do** or **Only titles**. You can also search for
   **Chat list** in the command palette.
3. To switch back, choose **The ADE's own**.

Both lists leave out archived chats and sub-agents. Pinned chats come
first in each section. Within each set, the most recently updated chat
comes first. Each section shows up to 50 chats at first. The **more**
button shows how many are left and adds up to 50 at a time.

## Configuration

The console remembers your choice in this browser. Installing the worker
leaves your current list in place.

## Make your own

Copy this folder next to the original in the workers repository. For
example, call your copy `my-chats`. Change three things.

1. Give the worker its own name. Replace `chat-lists` with `my-chats` in
   both package files, `iii.worker.yaml`, `src/assets.mjs` and
   `ui/build.mjs`. Add `my-chats/ui` to the root `pnpm-workspace.yaml`
   and run `pnpm install` from the repository root.
2. In `ui/page.tsx`, keep just the second registration. Use `pinned` as
   its id, `Pinned chats` as its title and `my-chats/titles.js` as its
   module path. Remove the old description.
3. Replace `ui/titles.tsx` with your list. This one shows only pins and
   uses the same button for long lists.

```tsx
import type { ChatListProps } from '@iii-dev/console-ui'
import { useMemo } from 'react'
import { visibleChats } from './src/lists'
import { Rows } from './src/Rows'

export default function PinnedChats({ chats, Row, narrow }: ChatListProps) {
  const pins = useMemo(() => visibleChats(chats).filter((chat) => chat.pinned), [chats])
  if (!pins.length) return <p>No pinned chats yet.</p>
  return <Rows chats={pins} Row={Row} narrow={narrow} />
}
```

When the copy is running, choose **Pinned chats** in **Settings**.
