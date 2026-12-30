import type { Host } from '@iii-dev/console-ui'

// A tab can ask for a module while the console is still registering it.
async function withRetry<T>(load: () => Promise<T>) {
  for (const delay of [100, 300]) {
    try {
      return await load()
    } catch {
      await new Promise((resolve) => setTimeout(resolve, delay))
    }
  }
  return load()
}

export default function setup(host: Host) {
  const { importModule } = host
  if (!host.looks || !importModule) return

  host.looks.offer('chat-list', {
    id: 'focus',
    title: 'By what they do',
    description: 'Group chats by status, starting with those that need you.',
    load: () => withRetry(() => importModule<typeof import('./list')>('chat-lists/list.js')),
  })
  host.looks.offer('chat-list', {
    id: 'titles',
    title: 'Only titles',
    description: 'One list with pinned chats first, then the newest.',
    load: () => withRetry(() => importModule<typeof import('./titles')>('chat-lists/titles.js')),
  })
}
