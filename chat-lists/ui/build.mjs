import { buildWorkerUi } from '@iii-dev/console-ui/build-worker-ui'

await buildWorkerUi({
  scope: 'chat-lists',
  entryPoints: ['page.tsx', 'list.tsx', 'titles.tsx'],
  lint: { strict: true },
})
