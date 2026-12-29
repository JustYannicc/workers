// @vitest-environment jsdom
import { onRichComposer } from './rich.fixture'

await onRichComposer(
  () => import('../../../questions/composer-questions.message.test'),
)
