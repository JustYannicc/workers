// @vitest-environment jsdom
import { onRichComposer } from './rich.fixture'

await onRichComposer()
await import('../../../Composer.edit-beside-draft.test')
