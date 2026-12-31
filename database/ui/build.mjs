import { buildWorkerUi } from '@iii-dev/console-ui/build-worker-ui'

await buildWorkerUi({
  scope: 'database',
  // Also in page.js, for the settings form, the palette and the
  // rows of calls. None keeps state:
  // each bundle has its own copy.
  pageModules: {
    'page-body.tsx': [
      'src/configuration/connection.ts',
      'src/configuration/model.ts',
      'src/lib/capabilities.ts',
      'src/lib/connection-icons.tsx',
      'src/lib/errors.ts',
      'src/lib/rpc.ts',
      'src/lib/secrets.ts',
      'src/lib/sql.ts',
      'src/page/db-data.ts',
      'zod',
    ],
  },
  keyframePrefixes: ['db-ui-'],
  lint: { strict: true },
})
