import { readdirSync, readFileSync } from 'node:fs'
import { expect, it } from 'vitest'

const read = (path: string) => readFileSync(path, 'utf8')
const SHARED = 'src/components/shadcn'
const TRACES = '../../packages/traces-ui/src/ui/shadcn'

it.each([
  `${SHARED}/popover.tsx`,
  `${SHARED}/dropdown-menu.tsx`,
  `${SHARED}/select.tsx`,
  `${TRACES}/popover.tsx`,
  `${TRACES}/dropdown-menu.tsx`,
  `${TRACES}/select.tsx`,
  'src/components/ui/Selector.tsx',
  'src/components/chat/lexical/FlipMenu.tsx',
  'src/components/workspace/TabStrip.tsx',
])('%s has a surface the page can shine through', (path) => {
  expect(read(path)).toMatch(/\bglass\b/)
})

it.each([
  `${SHARED}/dialog.tsx`,
  `${SHARED}/alert-dialog.tsx`,
  `${SHARED}/sheet.tsx`,
  `${SHARED}/tooltip.tsx`,
  'src/components/chat/Composer.tsx',
])('%s stays solid', (path) => {
  expect(read(path)).not.toMatch(/\bglass\b/)
})

it('keeps the menu that takes a key solid', () => {
  const judge = read('src/components/chat/JudgeSetupPill.tsx')
  expect(/<PopoverContent[^>]*>/.exec(judge)?.[0]).toMatch(/\bsolid\b/)
})

it('takes no key in the model picker, which the page shines through', () => {
  const picker = 'src/components/chat/model-picker'
  const files = readdirSync(picker, { recursive: true, encoding: 'utf8' })
    .filter((file) => /(?<!\.test)\.tsx$/.test(file))
    .map((file) => `${picker}/${file}`)
  expect(files).toContain(`${picker}/ProviderModelPicker.tsx`)
  for (const path of [...files, 'src/components/chat/ModelPicker.tsx'])
    expect(read(path), path).not.toMatch(
      /ProviderConfigurationPanel|ProviderSettingsForm|type="password"/,
    )
})

it("beats a worker's own menu surface, whatever the theme", () => {
  /** Classes, attributes and pseudo-classes: what decides here. */
  const weight = (selector: string) =>
    (selector.match(/\.[a-z-]+|\[[^\]]+\]|:root/g) ?? []).length
  const css = read('src/index.css')
  const ours = /^ +(:root\[data-glass\] [^{]+) \{/m.exec(css)?.[1] ?? ''
  for (const [file, name] of [
    ['../../judge/ui/styles.css', 'judge-ui-session-menu'],
    ['../../kanban/ui/styles.css', 'kb-menu'],
    ['../../kanban/ui/styles.css', 'kb-picker'],
  ]) {
    const theirs = read(file)
      .replace(/\/\*[\s\S]*?\*\//g, '')
      .split(/[{},;]/)
      .map((one) => one.trim())
      .filter((one) =>
        new RegExp(`\\.${name}(?![\\w-])[^ ]*( \\*\\))?$`).test(one),
      )
    expect(theirs.length, name).toBeGreaterThan(0)
    for (const selector of theirs) {
      expect(weight(ours), selector).toBeGreaterThan(weight(selector))
    }
  }
})
