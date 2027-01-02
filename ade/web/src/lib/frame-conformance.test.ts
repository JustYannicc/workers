import { globSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { expect, it } from 'vitest'

// Maximum number of direct strokes per source. Removing one is fine.
// Groups use card-frame (or card-edge for a ring), separators use row-line.
// Keep controls, status marks and surfaces that ask for a decision distinct.
const allowed: Record<string, number> = {
  'components/CommandPalette.tsx': 6, // keys, icon tiles and search field
  'components/ShortcutsDialog.tsx': 1, // keycaps
  'components/chat/AccountCard.tsx': 2, // radio with sign-in and expiry notices
  'components/chat/AcpSignInDialog.tsx': 1, // sign-in
  'components/chat/AcpSignInTerminal.tsx': 1, // sign-in
  'components/chat/AddProviderPanel.tsx': 5, // provider mark and add buttons
  'components/chat/AgentProfilePicker.tsx': 1, // selected button edge set separately
  'components/chat/AttachmentChip.tsx': 3, // thumbnails and actions
  'components/chat/Composer.tsx': 3, // message controls
  'components/chat/DeviceSignIn.tsx': 1, // device code
  'components/chat/DirectoryPicker.tsx': 1, // search field
  'components/chat/LimitCard.tsx': 1, // limit warning
  'components/chat/Message.tsx': 2, // quoted events
  'components/chat/ModelDetailsPopover.tsx': 2, // model picker details
  'components/chat/ModelLibraryDialog.tsx': 12, // draggable models, search and add controls
  'components/chat/ModelNoteMarker.tsx': 1, // model picker notes
  'components/chat/ModelPicker.tsx': 1, // model controls
  'components/chat/PinnedModelMenu.tsx': 5, // model shortcuts
  'components/chat/ProviderSignIn.tsx': 1, // sign-in
  'components/chat/QuestionNotice.tsx': 2, // pending question and error
  'components/chat/SkipPermissionsSwitch.tsx': 1, // permission control
  'components/chat/StarterPrompts.tsx': 1, // empty chat prompts
  'components/chat/SystemNotice.tsx': 3, // warnings
  'components/chat/coder/CoderDiff.tsx': 3, // diff boundaries
  'components/chat/coder/SearchView.tsx': 1, // truncated search warning
  'components/chat/coder/UpdateFileView.tsx': 1, // update warning
  'components/chat/conversation-design.css': 10, // copy, images, chips, thought rail, diff, composer and badges
  'components/chat/engine/FunctionsListView.tsx': 1, // function badges
  'components/chat/engine/ObserversListView.tsx': 2, // observer badges
  'components/chat/lexical/FlipMenu.tsx': 2, // composer suggestions
  'components/chat/sandbox/ErrorCard.tsx': 6, // sandbox error
  'components/chat/sandbox/shared.tsx': 1, // runtime badge
  'components/chat/sandbox/terminal/Terminal.tsx': 1, // terminal badge
  'components/function-call/FunctionCallCard.tsx': 5, // approval and code panes in the same protected card
  'components/observer-activity/ObserverDetails.tsx': 2, // timeline marks
  'components/onboarding/ChromiumMissingAction.tsx': 1, // missing browser warning
  'components/onboarding/ExploreStep.tsx': 1, // radio control
  'components/onboarding/JudgeStep.tsx': 4, // unavailable default, key field and checkbox
  'components/onboarding/ModelsStep.tsx': 2, // sign-in and key controls
  'components/onboarding/WelcomeStep.tsx': 3, // illustration
  'components/onboarding/parts.tsx': 3, // status chip and slow step notice
  'components/permissions/FilesystemAccessDialog.tsx': 1, // permission dialog
  'components/permissions/FilesystemAccessPrompt.tsx': 1, // permission prompt
  'components/projects/ProjectAutocompactSection.tsx': 1, // preset buttons
  'components/projects/ProjectSegments.tsx': 1, // radio controls
  'components/secrets/SecretKeyField.tsx': 2, // secret entry
  'components/shadcn/avatar.tsx': 1, // picture
  'components/shadcn/badge.tsx': 1, // outline variant
  'components/shadcn/button.tsx': 2, // button variants
  'components/ui/AgentProfileIcon.tsx': 1, // agent picture
  'components/ui/Annotations.tsx': 1, // floating note
  'components/ui/BottomSheet.tsx': 1, // floating sheet
  'components/ui/FormDialog.tsx': 1, // select field
  'components/ui/JumpPill.tsx': 1, // floating navigation button
  'components/ui/KeyHint.tsx': 1, // keycaps
  'components/ui/LiveBadge.tsx': 1, // status
  'components/workspace/MobileWorkspaceMenu.tsx': 1, // add button
  'components/workspace/pane-controls.tsx': 1, // drag handle
  'lib/markdown.tsx': 3, // inline code, quote and authored rule
  'pages/Configuration/components/SettingsNavigation.tsx': 3, // search field, keycap and icon
  'pages/Configuration/tabs/ConsoleSettingsTab.tsx': 2, // select and permission allowlist
  'pages/Configuration/tabs/WorkersTab/SaveBar.tsx': 1, // sticky save prompt
  'pages/Workers/components/WorkerSidebar.tsx': 5, // search field, keycap and version badges
  'pages/Workers/components/WorkerSurface.tsx': 1, // count badge
  'pages/Workers/components/kit.tsx': 1, // empty state icon
  'pages/Workers/container.tsx': 1, // state badge
  'pages/Workers/workers.css': 17, // badges, apply prompt, diff, controls and menus
  'styles/ui-recipes.css': 2, // table chips and switches
  'kanban/ui/src/filter-bar.css': 2, // filter controls
  'kanban/ui/src/list.css': 3, // chips, bulk menu and status
  'kanban/ui/src/plan.css': 6, // badges, icon, warning and choices
  'kanban/ui/src/ticket.css': 3, // title field, event icon and composer
  'kanban/ui/styles.css': 8, // controls, icons, drag cues and floating picker
  'chat-client/ui/styles.css': 1, // offline warning
  'sandbox-code-runner/ui/src/styles/family.css': 2, // copy and open buttons
  'sandbox-code-runner/ui/src/styles/page.css': 7, // meter, stop confirmation and controls
  'sandbox-code-runner/ui/styles.css': 1, // copy button
  'control-plane/ui/src/control-plane.css': 2, // decision and quoted text
  'iii-cloud/ui/src/css/add.css': 7, // steps, access prompts, controls and overlay
  'iii-cloud/ui/src/css/alerts.css': 4, // alert cards
  'iii-cloud/ui/src/css/check.css': 5, // decision, stop controls and agent question
  'iii-cloud/ui/src/css/cloud.css': 3, // metadata, environment buttons and filters
  'iii-cloud/ui/src/css/deploy.css': 2, // status notice and filter
  'iii-cloud/ui/src/css/deploys.css': 7, // rollback, stopped and failed deployments
  'iii-cloud/ui/src/css/find.css': 1, // filter control
  'iii-cloud/ui/src/css/held.css': 4, // pending deployment approval
  'iii-cloud/ui/src/css/legacy.css': 2, // proposal for review
  'iii-cloud/ui/src/css/logs.css': 5, // controls, histogram and missing log marks
  'iii-cloud/ui/src/css/manage.css': 5, // rollback, plan warnings and status chips
  'iii-cloud/ui/src/css/minichat.css': 3, // pill, agent question and field
  'iii-cloud/ui/src/css/overview.css': 3, // waiting action, graph and screenshot
  'iii-cloud/ui/src/css/resources.css': 2, // icon and select
  'iii-cloud/ui/src/css/settings.css': 5, // diff, required values and unsaved changes
  'iii-cloud/ui/src/css/setup.css': 4, // sign-in
  'iii-cloud/ui/src/css/shell.css': 10, // avatars, controls and floating menus
  'iii-cloud/ui/src/css/start.css': 1, // action button
  'iii-cloud/ui/src/css/values.css': 5, // secrets
  'iii-cloud/ui/src/css/workerconfig.css': 3, // secret changes and diff
}

function strokes(file: string, text: string) {
  const source = text.replace(/\/\*[\s\S]*?\*\/|^\s*\/\/.*$/gm, '')
  if (file.endsWith('.css')) {
    // The old edge inside a var() fallback is intentional on worker pages.
    return (
      source.match(
        /(?:^|[;{])\s*(?:border(?:-(?:color|top|bottom|left|right|block|inline))?|box-shadow)\s*:[^;{}]*?var\(--(?:color-edge|color-border|border|kb-hairline|color-rule)\)\s*(?=;|})/g,
      )?.length ?? 0
    )
  }
  const direct = source.match(/\b(?:border|divide|ring)-(?:edge|border)\b/g)
  // A bare border draws the base layer's border colour too.
  const implicit = source
    .split('\n')
    .filter(
      (line) =>
        /(?:^|[\s'"])border(?:[\s'"]|$)/.test(line) &&
        line.includes('rounded') &&
        !/\bborder-(?!dashed|solid|dotted)/.test(line),
    )
  return (direct?.length ?? 0) + implicit.length
}

it('keeps group frames and row dividers under style control', () => {
  const src = fileURLToPath(new URL('..', import.meta.url))
  const repo = join(src, '../../..')
  const workers =
    '{kanban,chat-client,sandbox-code-runner,control-plane,eval,iii-cloud}'
  const extra: string[] = []
  function check(root: string, file: string) {
    const count = strokes(file, readFileSync(join(root, file), 'utf8'))
    const limit = allowed[file] ?? 0
    if (count > limit) extra.push(`${file}: ${count} (allowed ${limit})`)
  }

  for (const file of globSync('**/*.{tsx,ts,css}', { cwd: src })) {
    if (/^(demo|stories)\/|\.(test|stories|spec)\./.test(file)) continue
    check(src, file)
  }
  for (const file of globSync(
    [`${workers}/ui/styles.css`, `${workers}/ui/src/**/*.css`],
    { cwd: repo },
  )) {
    check(repo, file)
  }
  expect(extra).toEqual([])
})
