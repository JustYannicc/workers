// @vitest-environment jsdom
import { onRichComposer } from './rich.fixture'

await onRichComposer(() => import('../../../ChatView.folder-row.test'))
