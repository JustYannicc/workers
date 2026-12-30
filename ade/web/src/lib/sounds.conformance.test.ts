import { readdirSync, readFileSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { expect, it } from 'vitest'

/**
 * Every sound can be switched off in Settings, General, Sounds. So code that
 * can make one is listed here: it asks `soundOn` first, or it says why it is
 * not a sound iii makes by itself. A new sound gets a line in `sounds.json`.
 */
const root = fileURLToPath(new URL('../../../../', import.meta.url))
const MAKES_SOUND =
  /\b(?:webkit)?AudioContext\s*\(|createOscillator|new Audio\(|\.vibrate\(|\bnew Impl\(|\bnew Ctor\(/
const ASKS = new Set([
  'ade/web/src/lib/completion-bell.ts',
  'ade/web/src/lib/ui-sounds.ts',
])
const NOT_FEEDBACK: Record<string, string> = {
  'voice/ui/src/lib/capture.ts': 'listens to the microphone, plays nothing',
  'voice/ui/src/lib/playback.ts': 'reads aloud what the person asked for',
}

const SOURCES =
  /^(?!.*(?:node_modules|\/dist\/|\.test\.|\.stories\.)).*\.(?:ts|tsx|js|mjs)$/

function files(dir: string): string[] {
  return readdirSync(join(root, dir), { recursive: true, encoding: 'utf8' })
    .map((file) => relative(root, join(root, dir, file)))
    .filter((file) => SOURCES.test(file))
}

it('knows every place that can make a sound', () => {
  const folders = readdirSync(root, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .flatMap(({ name }) => [`${name}/ui/src`, `${name}/native-ui/src`])
    .filter((dir) => {
      try {
        return readdirSync(join(root, dir)).length > 0
      } catch {
        return false
      }
    })
  const found = ['ade/web/src', ...folders]
    .flatMap(files)
    .filter((file) => MAKES_SOUND.test(readFileSync(join(root, file), 'utf8')))
  expect(found.sort()).toEqual([...ASKS, ...Object.keys(NOT_FEEDBACK)].sort())
  for (const file of ASKS)
    expect(readFileSync(join(root, file), 'utf8')).toMatch(/soundOn\('/)
})
