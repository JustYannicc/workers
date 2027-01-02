import { CARRY_ON_DESCRIPTION, CARRY_ON_TITLE } from '@/lib/limit-wait-words'
import {
  AFTER_RESTART_DESCRIPTION,
  AFTER_RESTART_TITLE,
} from '@/lib/after-restart'
import type { SettingsSearchField } from './settings-search'

/**
 * What settings search knows about the General page. The anchors are the DOM
 * ids `ConsoleSettingsTab` puts on its sections and rows: a result scrolls to
 * its row, or to the row's section while the row is hidden (the allowlist
 * row only shows in Auto mode). Keep this list in step with that page.
 */
export const GENERAL_ANCHOR = {
  appearance: 'settings-general-appearance',
  theme: 'settings-general-theme',
  contrast: 'settings-general-contrast',
  chatWidth: 'settings-general-chat-width',
  panelSpeed: 'settings-general-panel-speed',
  menuOpacity: 'settings-general-menu-opacity',
  math: 'settings-general-math',
  date: 'settings-general-date',
  clock: 'settings-general-clock',
  repositories: 'settings-general-repositories',
  agentCredits: 'settings-general-agent-credits',
  mergeMethod: 'settings-general-merge-method',
  diffs: 'settings-general-diffs',
  diffLayout: 'settings-general-diff-layout',
  diffColors: 'settings-general-diff-colors',
  diffWhitespace: 'settings-general-diff-whitespace',
  diffFiles: 'settings-general-diff-files',
  privacy: 'settings-general-privacy',
  broadcast: 'settings-general-broadcast',
  broadcastWords: 'settings-general-broadcast-words',
  effortDisplay: 'settings-general-effort-display',
  modelPicker: 'settings-general-model-picker',
  notifications: 'settings-general-notifications',
  completionBell: 'settings-general-completion-bell',
  uiSounds: 'settings-general-ui-sounds',
  soundCheck: 'settings-general-sound-check',
  machineWarnings: 'settings-general-machine-warnings',
  memoryWarning: 'settings-general-memory-warning',
  diskWarning: 'settings-general-disk-warning',
  cpuWarning: 'settings-general-cpu-warning',
  chat: 'settings-general-chat',
  sendKey: 'settings-general-send-key',
  openItems: 'settings-general-open-items',
  timeZone: 'settings-general-time-zone',
  followUp: 'settings-general-follow-up',
  afterRestart: 'settings-general-after-restart',
  composer: 'settings-general-composer',
  projects: 'settings-general-projects',
  sessionDescriptions: 'settings-general-session-descriptions',
  claudeAccounts: 'settings-general-claude-accounts',
  skipPermissions: 'settings-general-skip-permissions',
  carryOn: 'settings-general-carry-on',
  worktrees: 'settings-general-worktrees',
  worktreesFromRemote: 'settings-general-worktrees-from-remote',
  nextPrompt: 'settings-general-next-prompt',
  projectsFolder: 'settings-general-projects-folder',
  terminalSessions: 'settings-general-terminal-sessions',
  autocompact: 'settings-general-autocompact',
  harnesses: 'settings-general-harnesses',
  harnessDefault: 'settings-general-harness-default',
  newChats: 'settings-general-new-chats',
  defaultModel: 'settings-general-default-model',
  permissions: 'settings-general-permissions',
  defaultMode: 'settings-general-default-mode',
  allowlist: 'settings-general-allowlist',
  workspace: 'settings-general-workspace',
  newChat: 'settings-general-new-chat',
  askProject: 'settings-general-ask-project',
  tabLimit: 'settings-general-tab-limit',
  savedCopy: 'settings-general-saved-copy',
  providers: 'settings-general-providers',
  setup: 'settings-general-setup',
  modelProviders: 'settings-general-model-providers',
  filesystem: 'settings-general-filesystem',
  permanentRoots: 'settings-general-permanent-roots',
} as const

const A = GENERAL_ANCHOR

export const MACHINE_WARNINGS = [
  {
    kind: 'memory',
    label: 'Memory is low',
    anchor: A.memoryWarning,
    keywords: ['ram'],
  },
  {
    kind: 'disk',
    label: 'A disk is almost full',
    anchor: A.diskWarning,
    keywords: ['storage', 'space'],
  },
  {
    kind: 'cpu',
    label: 'Machine is overloaded',
    anchor: A.cpuWarning,
    keywords: ['cpu', 'processor'],
  },
] as const

const BASE_FIELDS: SettingsSearchField[] = [
  {
    key: 'appearance',
    label: 'Appearance',
    trail: [],
    anchor: A.appearance,
  },
  {
    key: 'theme',
    label: 'Interface theme',
    trail: ['Appearance'],
    description: 'System matches your device.',
    keywords: ['light', 'dark', 'system', 'color scheme', 'mode'],
    anchor: A.theme,
  },
  {
    key: 'contrast',
    label: 'Contrast',
    trail: ['Appearance'],
    description: 'System follows your device.',
    keywords: ['readable', 'accessibility', 'softer', 'more', 'borders'],
    anchor: A.contrast,
  },
  {
    key: 'chat-width',
    label: 'Chat width',
    trail: ['Appearance'],
    description: 'How wide messages and the composer can grow.',
    keywords: ['wide', 'full', 'comfortable', 'column', 'messages'],
    anchor: A.chatWidth,
  },
  {
    key: 'panel-speed',
    label: 'Panel animation',
    trail: ['Appearance'],
    description: 'How long panels take to open.',
    keywords: ['motion', 'speed', 'slide', 'duration', 'sidebar'],
    anchor: A.panelSpeed,
  },
  {
    key: 'menu-opacity',
    label: 'Menu opacity',
    trail: ['Appearance'],
    description: 'How much of the page shines through menus.',
    keywords: [
      'glass',
      'transparent',
      'see-through',
      'blur',
      'solid',
      'popover',
    ],
    anchor: A.menuOpacity,
  },
  {
    key: 'math',
    label: 'Math formulas',
    trail: ['Appearance'],
    description: 'Draw LaTeX in replies as formulas.',
    keywords: ['latex', 'tex', 'katex', 'maths', 'equation', 'formula'],
    anchor: A.math,
  },
  {
    key: 'date',
    label: 'Date format',
    trail: ['Appearance'],
    keywords: ['day', 'month', 'year', 'system', 'dd.mm.yyyy', 'yyyy-mm-dd'],
    anchor: A.date,
  },
  {
    key: 'clock',
    label: 'Time format',
    trail: ['Appearance'],
    keywords: ['clock', '12-hour', '24-hour', 'AM', 'PM', 'system'],
    anchor: A.clock,
  },
  { key: 'diffs', label: 'Diffs', trail: [], anchor: A.diffs },
  {
    key: 'diff-layout',
    label: 'Diff layout',
    trail: ['Diffs'],
    description: 'Show diffs stacked or side by side.',
    keywords: ['split', 'stacked', 'unified', 'side by side', 'changes'],
    anchor: A.diffLayout,
  },
  {
    key: 'diff-colors',
    label: 'Diff colors',
    trail: ['Diffs'],
    description: 'Colors for added and removed lines, and for their counts.',
    keywords: ['colour', 'color blind', 'red', 'green', 'blue', 'orange'],
    anchor: A.diffColors,
  },
  {
    key: 'diff-whitespace',
    label: 'Hide whitespace changes',
    trail: ['Diffs'],
    keywords: ['spaces', 'tabs', 'indent', 'line ends', 'diff'],
    anchor: A.diffWhitespace,
  },
  {
    key: 'diff-files',
    label: 'Default diff file state',
    trail: ['Diffs'],
    description: 'Start with files expanded or collapsed.',
    keywords: ['fold', 'collapse', 'expand', 'open', 'closed', 'code'],
    anchor: A.diffFiles,
  },
  {
    key: 'privacy',
    label: 'Privacy',
    trail: [],
    anchor: A.privacy,
  },
  {
    key: 'broadcast',
    label: 'Broadcast mode',
    trail: ['Privacy'],
    description: 'Hides personal details on a stream or a shared screen.',
    keywords: [
      'stream',
      'streamer',
      'share screen',
      'record',
      'hide',
      'blur',
      'email',
      'ip address',
      'redact',
    ],
    anchor: A.broadcast,
  },
  {
    key: 'broadcast-words',
    label: 'Also hide these',
    trail: ['Privacy'],
    description: 'Your own words for broadcast mode.',
    keywords: ['client', 'name', 'address', 'words', 'redact'],
    anchor: A.broadcastWords,
  },
  {
    key: 'modelPicker',
    label: 'Model picker',
    trail: ['Appearance'],
    description: 'How the model picker looks.',
    keywords: ['style', 'look', 'T3 Code', 'harness', 'effort'],
    anchor: A.modelPicker,
  },
  {
    key: 'effort-display',
    label: 'Effort display',
    trail: ['Appearance'],
    description:
      'Show the effort beside the model as its name, such as High, or as bars.',
    keywords: ['reasoning', 'thinking', 'level', 'word', 'bars', 'composer'],
    anchor: A.effortDisplay,
  },
  {
    key: 'notifications',
    label: 'Notifications',
    trail: [],
    anchor: A.notifications,
  },
  {
    key: 'completion-bell',
    label: 'Completion bell',
    trail: ['Notifications'],
    description: 'Rings when a chat finishes.',
    keywords: ['sound', 'audio', 'chime', 'tone', 'finished'],
    anchor: A.completionBell,
  },
  {
    key: 'ui-sounds',
    label: 'Interface sounds',
    trail: ['Notifications'],
    description: 'Soft sounds when you open or switch models.',
    keywords: ['sound', 'audio', 'click', 'effects', 'model switch'],
    anchor: A.uiSounds,
  },
  {
    key: 'sound-check',
    label: 'Sound check',
    trail: ['Notifications'],
    description: 'Play the bell to test your sound.',
    keywords: ['test bell', 'audio'],
    anchor: A.soundCheck,
  },
  {
    key: 'machine-warnings',
    label: 'Machine warnings',
    trail: [],
    description: 'Show warnings about the engine’s machine on this device.',
    anchor: A.machineWarnings,
  },
  ...MACHINE_WARNINGS.map(({ kind, label, anchor, keywords }) => ({
    key: `${kind}-warning`,
    label,
    trail: ['Machine warnings'],
    keywords: [...keywords],
    anchor,
  })),
  {
    key: 'chat',
    label: 'Chat',
    trail: [],
    anchor: A.chat,
  },
  {
    key: 'send-key',
    label: 'Send messages with',
    trail: ['Chat'],
    description:
      'Enter, Cmd/Ctrl + Enter, Alt + Enter, or Shift + Enter sends; the others add a new line.',
    keywords: [
      'enter',
      'return',
      'shift',
      'cmd',
      'ctrl',
      'alt',
      'option',
      'submit',
      'newline',
      'new line',
      'keyboard',
      'composer',
    ],
    anchor: A.sendKey,
  },
  {
    key: 'open-items',
    label: 'Open pull requests and issues here',
    trail: ['Chat'],
    description: 'Beside the chat, instead of on the website.',
    keywords: ['pr', 'link', 'website', 'browser', 'tab'],
    anchor: A.openItems,
  },
]

/** Repositories, on a harness that keeps them. */
const REPOSITORY_FIELDS: SettingsSearchField[] = [
  {
    key: 'repositories',
    label: 'Repositories',
    trail: [],
    anchor: A.repositories,
  },
  {
    key: 'agent-credits',
    label: 'Remove agent credits when merging',
    trail: ['Repositories'],
    description:
      'What agents write about themselves, when you merge in the console.',
    keywords: ['co-author', 'claude', 'codex', 'squash', 'commit message'],
    anchor: A.agentCredits,
  },
  {
    key: 'merge-method',
    label: 'Default merge method',
    trail: ['Repositories'],
    description: 'What a pull request is merged with.',
    keywords: ['squash', 'rebase', 'pr'],
    anchor: A.mergeMethod,
  },
  {
    key: 'time-zone',
    label: 'Tell agents your time zone',
    trail: ['Chat'],
    description:
      'Sent with your messages, so that the agent knows which day it is for you.',
    keywords: ['time zone', 'timezone', 'date', 'day', 'today', 'privacy'],
    anchor: A.timeZone,
  },
  {
    key: 'follow-up',
    label: 'Follow-up behavior',
    trail: ['Chat'],
    description:
      'A message joins the running turn, or waits in the queue until it has ended.',
    keywords: ['steer', 'queue', 'follow-up', 'interrupt', 'running', 'wait'],
    anchor: A.followUp,
  },
  {
    key: 'composer',
    label: 'Rich text composer',
    trail: ['Chat'],
    description: 'Shows bold, headings, lists and code as you type.',
    keywords: ['message box', 'editor', 'markdown', 'formatting'],
    anchor: A.composer,
  },
]

/** Chat › Projects, on an engine with chat projects (chat-projects §1.3.7). */
const PROJECT_FIELDS: SettingsSearchField[] = [
  {
    key: 'projects',
    label: 'Projects',
    trail: ['Chat'],
    description: 'Group folders and the chats started in them.',
    keywords: ['project', 'folders', 'group', 'new project', 'colour', 'color'],
    anchor: A.projects,
  },
]

/** Chat › Session descriptions, on a harness that still writes them. */
const DESCRIPTION_FIELDS: SettingsSearchField[] = [
  {
    key: 'session-descriptions',
    label: 'Session descriptions',
    trail: ['Chat'],
    description: 'Stop agents writing them; they are no longer shown.',
    keywords: [
      'description',
      'agent',
      'summary',
      'set-description',
      'up to date',
    ],
    anchor: A.sessionDescriptions,
  },
]

/** Chat › Claude Code accounts, on an engine with `harness::retry` (chat-projects §4.3.1). */
const CLAUDE_ACCOUNT_FIELDS: SettingsSearchField[] = [
  {
    key: 'claude-accounts',
    label: 'Claude Code accounts',
    trail: ['Chat'],
    description: 'Sign in, and pick an account per project.',
    keywords: [
      'claude code',
      'account',
      'usage',
      'limit',
      'global account',
      'tmux',
      'sign in',
    ],
    anchor: A.claudeAccounts,
  },
]

/**
 * Chat › Skip permission prompts, where the harness reports `claude_code` in
 * its chat settings and the engine has the `claude-code` harness
 * (claude-code-skip-permissions §5, D8).
 */
const SKIP_PERMISSION_FIELDS: SettingsSearchField[] = [
  {
    key: 'skip-permissions',
    label: 'Skip permission prompts',
    trail: ['Chat'],
    description: 'Claude Code edits files and runs commands without asking.',
    keywords: [
      'claude code',
      'permissions',
      'prompts',
      'ask',
      'approve',
      'bypass',
      'dangerously-skip-permissions',
      'yolo',
    ],
    anchor: A.skipPermissions,
  },
]

/** Chat › Carry on after a usage limit, where the harness reports `limits` in its chat settings. */
const CARRY_ON_FIELDS: SettingsSearchField[] = [
  {
    key: 'carry-on',
    label: CARRY_ON_TITLE,
    trail: ['Chat'],
    description: CARRY_ON_DESCRIPTION,
    keywords: ['limit', 'quota', 'wait', 'resume', 'continue', 'reset'],
    anchor: A.carryOn,
  },
]

/** Chat › Queue after a restart, where the harness reports `queue` in its chat settings. */
const AFTER_RESTART_FIELDS: SettingsSearchField[] = [
  {
    key: 'after-restart',
    label: AFTER_RESTART_TITLE,
    trail: ['Chat'],
    description: AFTER_RESTART_DESCRIPTION.wait,
    keywords: ['update', 'queued', 'resume', 'continue', 'hold', 'go on'],
    anchor: A.afterRestart,
  },
]

/** New chats, on a harness that keeps what they start on. */
const NEW_CHATS_FIELDS: SettingsSearchField[] = [
  {
    key: 'default-model',
    label: 'Model',
    trail: ['New chats'],
    description: 'Default model for new chats. Projects can override it.',
    keywords: ['default', 'effort', 'reasoning', 'start', 'new chat'],
    anchor: A.defaultModel,
  },
]

/** Chat › worktrees, where the harness reports `worktrees` in its chat settings. */
const WORKTREE_FIELDS: SettingsSearchField[] = [
  {
    key: 'worktrees',
    label: 'New chats in their own worktree',
    trail: ['Chat'],
    description: 'A chat in a git repository gets its own folder and branch.',
    keywords: ['git', 'branch', 'checkout', 'folder', 'remote', 'fetch'],
    anchor: A.worktrees,
  },
]

/** Chat › Suggest the next prompt, on a harness with `harness::next-prompt`. */
const NEXT_PROMPT_FIELDS: SettingsSearchField[] = [
  {
    key: 'next-prompt',
    label: 'Suggest the next prompt',
    trail: ['Chat'],
    description: 'After a reply, show what you might write next.',
    keywords: ['suggestion', 'prediction', 'tab', 'autocomplete', 'composer'],
    anchor: A.nextPrompt,
  },
]

export const PROJECTS_FOLDER_TITLE = 'Folder for projects'
export const PROJECTS_FOLDER_DESCRIPTION =
  'Clones and new projects go here. Empty is your home folder.'

/** Chat › the folder for projects, on a harness that has it. */
const PROJECTS_FOLDER_FIELDS: SettingsSearchField[] = [
  {
    key: 'projects-folder',
    label: PROJECTS_FOLDER_TITLE,
    trail: ['Chat'],
    description: PROJECTS_FOLDER_DESCRIPTION,
    keywords: ['clone', 'repository', 'git', 'path', 'directory', 'default'],
    anchor: A.projectsFolder,
  },
]

/** Chat › New Claude Code sessions, where provider-claude-code finds them. */
const TERMINAL_SESSION_FIELDS: SettingsSearchField[] = [
  {
    key: 'terminal-sessions',
    label: 'New Claude Code sessions',
    trail: ['Chat'],
    description:
      'When one starts in a terminal, ask whether to continue it here.',
    keywords: [
      'claude code',
      'terminal',
      'import',
      'continue',
      'ask',
      'notice',
    ],
    anchor: A.terminalSessions,
  },
]

/** Chat › Auto-compact, on a harness with `harness::autocompact::models` (chat-projects §3.3.1). */
const AUTOCOMPACT_FIELDS: SettingsSearchField[] = [
  {
    key: 'autocompact',
    label: 'Auto-compact',
    trail: ['Chat'],
    description: "Compact chats at a size, or at the model's limit.",
    keywords: [
      'compact',
      'autocompact',
      'claude code',
      'context',
      'tokens',
      'summary',
      'limit',
    ],
    anchor: A.autocompact,
  },
]

/** Harnesses, on an engine with `harness::harnesses::list` (chat harnesses M2). */
const HARNESS_FIELDS: SettingsSearchField[] = [
  {
    key: 'harnesses',
    label: 'Harnesses',
    trail: [],
    description: 'What runs your chats: iii, or an agent such as Claude Code.',
    keywords: ['harness', 'agent loop', 'claude code', 'codex', 'iii'],
    anchor: A.harnesses,
  },
  {
    key: 'harness-default',
    label: 'Default for new chats',
    trail: ['Harnesses'],
    description: 'What a new chat starts on.',
    keywords: ['harness', 'default'],
    anchor: A.harnessDefault,
  },
]

const PERMISSION_FIELDS: SettingsSearchField[] = [
  {
    key: 'permissions',
    label: 'Permissions',
    trail: [],
    anchor: A.permissions,
  },
  {
    key: 'default-mode',
    label: 'Default permission mode',
    trail: ['Permissions'],
    description:
      'Manual always asks. Auto runs allowlisted functions. Full never asks.',
    keywords: ['manual', 'auto', 'full', 'approval', 'approve'],
    anchor: A.defaultMode,
  },
  {
    key: 'allowlist',
    label: 'Auto-mode allowlist',
    trail: ['Permissions'],
    description: 'Functions Auto mode runs without asking.',
    keywords: ['allow list', 'approval', 'approve'],
    anchor: A.allowlist,
    fallbackAnchor: A.defaultMode,
  },
]

const TRAILING_FIELDS: SettingsSearchField[] = [
  {
    key: 'workspace',
    label: 'Workspace',
    trail: [],
    anchor: A.workspace,
  },
  {
    key: 'new-chat',
    label: 'New chat opens',
    trail: ['Workspace'],
    description: 'What the New chat button opens.',
    keywords: ['new chat', 'dialog', 'blank', 'welcome', 'compose'],
    anchor: A.newChat,
  },
  {
    key: 'saved-copy',
    label: 'Last chats while connecting',
    trail: ['Workspace'],
    description:
      'Keeps the chat list and the end of your last ten chats in this browser and shows them until the engine answers.',
    keywords: ['saved', 'copy', 'cache', 'offline', 'browser', 'privacy'],
    anchor: A.savedCopy,
  },
  {
    key: 'ask-project',
    label: 'Ask which project',
    trail: ['Workspace'],
    description: 'Whether a new chat asks which project it is for.',
    keywords: ['new chat', 'project', 'folder', 'last used', 'question'],
    anchor: A.askProject,
    fallbackAnchor: A.newChat,
  },
  {
    key: 'tab-limit',
    label: 'Tab limit',
    trail: ['Workspace'],
    description: 'The most tabs you can have open.',
    keywords: ['tabs', 'maximum'],
    anchor: A.tabLimit,
  },
  {
    key: 'providers',
    label: 'Providers',
    trail: [],
    anchor: A.providers,
  },
  {
    key: 'setup',
    label: 'Setup',
    trail: ['Providers'],
    description: 'Connect a provider, add a decision model or take the tour.',
    keywords: [
      'setup',
      'set up',
      'wizard',
      'onboarding',
      'tour',
      'learn-iii',
      'getting started',
      'welcome',
    ],
    anchor: A.setup,
  },
  {
    key: 'model-providers',
    label: 'Model providers',
    trail: ['Providers'],
    description: 'API keys and endpoints live in LLM Router.',
    keywords: ['api keys', 'LLM router'],
    anchor: A.modelProviders,
  },
  {
    key: 'filesystem',
    label: 'Filesystem access',
    trail: [],
    anchor: A.filesystem,
  },
  {
    key: 'permanent-roots',
    label: 'Shared folders',
    trail: ['Filesystem access'],
    description: 'Folders every chat can use.',
    keywords: ['directories', 'permanent roots', 'host roots', 'grants'],
    anchor: A.permanentRoots,
  },
]

/**
 * The General page's searchable fields; Harnesses, Permissions, Projects,
 * Session descriptions, Claude Code accounts, Skip permission prompts, New
 * Claude Code sessions and Auto-compact only when they render.
 */
export function generalSearchFields(
  approvalGateAvailable: boolean,
  chat: {
    projects?: boolean
    descriptions?: boolean
    claudeAccounts?: boolean
    skipPermissions?: boolean
    carryOn?: boolean
    afterRestart?: boolean
    worktrees?: boolean
    nextPrompt?: boolean
    projectsFolder?: boolean
    autocompact?: boolean
    harnesses?: boolean
    repositories?: boolean
    newChats?: boolean
    terminalSessions?: boolean
  } = {},
): SettingsSearchField[] {
  return [
    ...BASE_FIELDS,
    ...(chat.harnesses ? HARNESS_FIELDS : []),
    ...(chat.repositories ? REPOSITORY_FIELDS : []),
    ...(chat.newChats ? NEW_CHATS_FIELDS : []),
    ...(chat.projects ? PROJECT_FIELDS : []),
    ...(chat.descriptions ? DESCRIPTION_FIELDS : []),
    ...(chat.claudeAccounts ? CLAUDE_ACCOUNT_FIELDS : []),
    ...(chat.skipPermissions ? SKIP_PERMISSION_FIELDS : []),
    ...(chat.carryOn ? CARRY_ON_FIELDS : []),
    ...(chat.afterRestart ? AFTER_RESTART_FIELDS : []),
    ...(chat.worktrees ? WORKTREE_FIELDS : []),
    ...(chat.nextPrompt ? NEXT_PROMPT_FIELDS : []),
    ...(chat.projectsFolder ? PROJECTS_FOLDER_FIELDS : []),
    ...(chat.terminalSessions ? TERMINAL_SESSION_FIELDS : []),
    ...(chat.autocompact ? AUTOCOMPACT_FIELDS : []),
    ...(approvalGateAvailable ? PERMISSION_FIELDS : []),
    ...TRAILING_FIELDS,
  ]
}
