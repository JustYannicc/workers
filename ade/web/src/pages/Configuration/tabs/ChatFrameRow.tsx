import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/shadcn/select'
import {
  chooseChatFrame,
  useChatFrames,
  useChosenChatFrame,
} from '@/lib/chat-frame'
import { SettingsRow } from '../components/primitives'
import { GENERAL_ANCHOR } from '../lib/general-settings-index'

/** How a chat and its side panel stand. */
export function ChatFrameRow() {
  const frames = useChatFrames()
  const chosen = useChosenChatFrame()
  const options = frames.map(({ key, title, path }) => ({
    value: key,
    label: path ? `${title} (${path})` : title,
  }))
  const current = frames.find((frame) => frame.key === chosen)
  if (!current) options.push({ value: chosen, label: `${chosen}, not running` })
  return (
    <SettingsRow
      id={GENERAL_ANCHOR.chatFrame}
      label="Chat layout"
      description={
        current?.description ??
        'How a chat and its side panel stand, in this browser.'
      }
      control={
        <Select
          value={chosen}
          onValueChange={(value) => chooseChatFrame(value as string)}
          items={options}
        >
          <SelectTrigger aria-label="Chat layout" className="min-w-40">
            <SelectValue />
          </SelectTrigger>
          <SelectContent
            align="end"
            className="w-auto min-w-(--anchor-width) max-w-(--available-width)"
          >
            {options.map(({ value, label }) => (
              <SelectItem key={value} value={value}>
                {label}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      }
    />
  )
}
