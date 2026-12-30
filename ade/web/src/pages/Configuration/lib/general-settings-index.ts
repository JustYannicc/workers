import { CARRY_ON_DESCRIPTION, CARRY_ON_TITLE } from '@/lib/limit-wait-words'
import type { SettingsSearchField } from './settings-search'

/**
 * What settings search knows about the General page. The anchors are the DOM
 * ids `ConsoleSettingsTab` puts on its sections and rows: a result scrolls to
 * its row, or to the row's section while the row is hidden (the allowlist
 * row only shows in Auto mode, the swipe's only on a touchscreen). Keep this list in step with that page.
 */
export const GENERAL_ANCHOR = {
  appearance: 'settings-general-appearance',
  theme: 'settings-general-theme',
  language: 'settings-general-language',
  lightTheme: 'settings-general-light-theme',
  darkTheme: 'settings-general-dark-theme',
  addedThemes: 'settings-general-added-themes',
  contrast: 'settings-general-contrast',
  chatWidth: 'settings-general-chat-width',
  sharedPanelWidth: 'settings-general-shared-panel-width',
  effortDisplay: 'settings-general-effort-display',
  panelSpeed: 'settings-general-panel-speed',
  menuOpacity: 'settings-general-menu-opacity',
  ownCss: 'settings-general-own-css',
  chatPicture: 'settings-general-chat-picture',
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
  openChanges: 'settings-general-open-changes',
  privacy: 'settings-general-privacy',
  broadcast: 'settings-general-broadcast',
  broadcastWords: 'settings-general-broadcast-words',
  chatRows: 'settings-general-chat-rows',
  diffFiles: 'settings-general-diff-files',
  rowSwipe: 'settings-general-row-swipe',
  notifications: 'settings-general-notifications',
  completionBell: 'settings-general-completion-bell',
  chatNotices: 'settings-general-chat-notifications',
  noticesOnlyNeedsYou: 'settings-general-notifications-only-needs-you',
  noticesNames: 'settings-general-notifications-names',
  noticesWords: 'settings-general-notifications-words',
  noticesPhone: 'settings-general-notifications-phone',
  noticesQuietHours: 'settings-general-notifications-quiet-hours',
  uiSounds: 'settings-general-ui-sounds',
  soundCheck: 'settings-general-sound-check',
  chat: 'settings-general-chat',
  sendKey: 'settings-general-send-key',
  composer: 'settings-general-composer',
  skillPhrases: 'settings-general-skill-phrases',
  skillMeaning: 'settings-general-skill-meaning',
  timeZone: 'settings-general-time-zone',
  linkBrowser: 'settings-general-link-browser',
  fileLinks: 'settings-general-file-links',
  openItems: 'settings-general-open-items',
  followUp: 'settings-general-follow-up',
  chatDetail: 'settings-general-chat-detail',
  foldUpdates: 'settings-general-fold-updates',
  projects: 'settings-general-projects',
  sessionDescriptions: 'settings-general-session-descriptions',
  tellDevice: 'settings-general-tell-device',
  deviceName: 'settings-general-device-name',
  claudeAccounts: 'settings-general-claude-accounts',
  skipPermissions: 'settings-general-skip-permissions',
  worktrees: 'settings-general-worktrees',
  worktreesFromRemote: 'settings-general-worktrees-from-remote',
  carryOn: 'settings-general-carry-on',
  nextPrompt: 'settings-general-next-prompt',
  autocompact: 'settings-general-autocompact',
  tools: 'settings-general-tools',
  harnesses: 'settings-general-harnesses',
  harnessDefault: 'settings-general-harness-default',
  newChats: 'settings-general-new-chats',
  defaultModel: 'settings-general-default-model',
  registryAgents: 'settings-general-registry-agents',
  permissions: 'settings-general-permissions',
  defaultMode: 'settings-general-default-mode',
  allowlist: 'settings-general-allowlist',
  alwaysAsk: 'settings-general-always-ask',
  needsNoHuman: 'settings-general-needs-no-human',
  workspace: 'settings-general-workspace',
  newChat: 'settings-general-new-chat',
  askProject: 'settings-general-ask-project',
  tabLimit: 'settings-general-tab-limit',
  savedCopy: 'settings-general-saved-copy',
  shortcuts: 'settings-general-shortcuts',
  providers: 'settings-general-providers',
  setup: 'settings-general-setup',
  modelProviders: 'settings-general-model-providers',
  filesystem: 'settings-general-filesystem',
  permanentRoots: 'settings-general-permanent-roots',
} as const

export const TELL_DEVICE_TITLE = 'Tell agents which device you write on'
export const DEVICE_NAME_TITLE = 'Name of this device'

const A = GENERAL_ANCHOR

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
    key: 'light-theme',
    label: 'Light theme',
    trail: ['Appearance'],
    description: 'The colours while iii is light.',
    keywords: ['colors', 'palette', 'grove', 'ocean', 'ember', 'iris'],
    anchor: A.lightTheme,
  },
  {
    key: 'dark-theme',
    label: 'Dark theme',
    trail: ['Appearance'],
    description: 'The colours while iii is dark.',
    keywords: ['colors', 'palette', 'grove', 'ocean', 'ember', 'iris'],
    anchor: A.darkTheme,
  },
  {
    key: 'added-themes',
    label: 'Your themes',
    trail: ['Appearance'],
    description: 'Make a theme, or add one from a file.',
    keywords: [
      'theme editor',
      'import',
      'export',
      'vs code',
      't3 code',
      'file',
      'json',
    ],
    anchor: A.addedThemes,
  },
  {
    key: 'language',
    // eslint-disable-next-line console/no-untranslated-copy -- the settings search is English so far
    label: 'Language',
    trail: ['Appearance'],
    keywords: [
      'translation',
      'locale',
      'english',
      'german',
      'deutsch',
      'sprache',
    ],
    anchor: A.language,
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
    key: 'shared-panel-width',
    label: 'Shared panel width',
    trail: ['Appearance'],
    description: 'Use one side panel width in every chat.',
    keywords: ['right', 'side', 'panel', 'browser', 'resize', 'size', 'every'],
    anchor: A.sharedPanelWidth,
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
    key: 'own-css',
    label: 'Your own CSS',
    trail: ['Appearance'],
    description: 'For the text of the chat and the list of chats.',
    keywords: ['custom css', 'style', 'font', 'colors', 'stylesheet'],
    anchor: A.ownCss,
  },
  {
    key: 'chat-picture',
    label: 'Background picture',
    trail: ['Appearance'],
    description: 'One of your own, behind the messages.',
    keywords: ['background', 'image', 'wallpaper', 'photo', 'chat'],
    anchor: A.chatPicture,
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
    key: 'open-changes',
    label: 'Open changes when a turn finishes',
    trail: ['Diffs'],
    keywords: ['panel', 'auto open', 'source control', 'review', 'ide'],
    anchor: A.openChanges,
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
    key: 'chat-rows',
    label: 'Chat rows',
    trail: ['Appearance'],
    description: 'Choose what each chat in the sidebar shows, and where.',
    keywords: ['sidebar', 'layout', 'customize', 'project', 'harness', 'time'],
    anchor: A.chatRows,
  },
  {
    key: 'row-swipe',
    label: 'Swipe a chat',
    trail: ['Appearance'],
    description: 'What a swipe on a chat in the list does, on a touchscreen.',
    keywords: ['gesture', 'touch', 'phone', 'archive', 'snooze', 'pin'],
    anchor: A.rowSwipe,
    fallbackAnchor: A.chatRows,
  },
  {
    key: 'notifications',
    label: 'Notifications',
    trail: [],
    anchor: A.notifications,
  },
]

/** Notifications › Completion bell, on an engine without chat notices. */
const BELL_FIELDS: SettingsSearchField[] = [
  {
    key: 'completion-bell',
    label: 'Completion bell',
    trail: ['Notifications'],
    description: 'Rings when a chat finishes.',
    keywords: ['sound', 'audio', 'chime', 'tone', 'finished'],
    anchor: A.completionBell,
  },
]

/** Notifications for chats, on a harness with `harness::notices::*`. */
const NOTICE_FIELDS: SettingsSearchField[] = [
  {
    key: 'chat-notifications',
    label: 'Chat notifications',
    trail: ['Notifications'],
    description: 'When a chat finishes, fails or needs you, on this device.',
    keywords: [
      'notification',
      'sound',
      'bell',
      'alert',
      'completion',
      'input',
      'approval',
      'desktop',
      'toast',
    ],
    anchor: A.chatNotices,
  },
]

/** What only a harness that tells of chats has. */
const CHAT_NOTICE_FIELDS: SettingsSearchField[] = [
  {
    key: 'notifications-only-needs-you',
    label: 'Only when a chat needs me',
    trail: ['Notifications'],
    description: 'Finished turns stay quiet.',
    keywords: ['quiet', 'completion', 'finished', 'approval', 'failure'],
    anchor: A.noticesOnlyNeedsYou,
  },
  {
    key: 'notifications-names',
    label: 'Show chat names in system notifications',
    trail: ['Notifications'],
    keywords: ['privacy', 'title', 'name', 'hide'],
    anchor: A.noticesNames,
  },
]

/** What the notifications worker brings. */
const SENT_FIELDS: SettingsSearchField[] = [
  {
    key: 'notifications-words',
    label: 'Show what agents send in system notifications',
    trail: ['Notifications'],
    keywords: ['privacy', 'words', 'title', 'hide', 'locked'],
    anchor: A.noticesWords,
  },
]

/** The phone, once a worker offers a way to one. */
const PHONE_NOTICE_FIELDS: SettingsSearchField[] = [
  {
    key: 'notifications-phone',
    label: 'Phone',
    trail: ['Notifications'],
    description: 'What reaches your phone, set once for all devices.',
    keywords: ['push', 'mobile', 'notification'],
    anchor: A.noticesPhone,
  },
  {
    key: 'notifications-quiet-hours',
    label: 'Quiet hours',
    trail: ['Notifications'],
    description: 'Only what needs you reaches your phone.',
    keywords: ['night', 'do not disturb', 'phone', 'sleep'],
    anchor: A.noticesQuietHours,
    fallbackAnchor: A.noticesPhone,
  },
]

const SOUND_AND_CHAT_FIELDS: SettingsSearchField[] = [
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
    key: 'composer',
    label: 'Rich text composer',
    trail: ['Chat'],
    description: 'Shows bold, headings, lists and code as you type.',
    keywords: ['message box', 'editor', 'markdown', 'formatting'],
    anchor: A.composer,
  },
  {
    key: 'skill-phrases',
    label: 'Skill phrases',
    trail: ['Chat'],
    description: 'Words in your message take a skill along.',
    keywords: ['skills', 'triggers', 'highlight', 'composer'],
    anchor: A.skillPhrases,
    fallbackAnchor: A.composer,
  },
  {
    key: 'skill-meaning',
    label: 'Skills by meaning',
    trail: ['Chat'],
    description: 'Offers a skill that fits a sentence, without its phrase.',
    keywords: ['skills', 'judge', 'decision model', 'suggest', 'privacy'],
    anchor: A.skillMeaning,
    fallbackAnchor: A.composer,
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
    key: 'link-browser',
    label: 'Open links in',
    trail: ['Chat'],
    description: "Your browser, or iii's beside the chat.",
    keywords: ['links', 'url', 'browser', 'localhost', 'external', 'website'],
    anchor: A.linkBrowser,
  },
  {
    key: 'file-links',
    label: 'Open file links in',
    trail: ['Chat'],
    description: 'Where a file link in a message or in the message box opens.',
    keywords: ['file', 'link', 'panel', 'window', 'dialog', 'IDE', 'click'],
    anchor: A.fileLinks,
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
    description: 'What agents write about themselves in merge messages.',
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
    key: 'follow-up',
    label: 'Follow-up behavior',
    trail: ['Chat'],
    description:
      'A message joins the running turn, or waits in the queue until it has ended.',
    keywords: ['steer', 'queue', 'follow-up', 'interrupt', 'running', 'wait'],
    anchor: A.followUp,
  },
  {
    key: 'chat-detail',
    label: 'Detail in chats',
    trail: ['Chat'],
    description:
      'Show all, fold finished turns, hide successful calls, hide all calls, or Zen: only your messages and the final reply.',
    keywords: [
      'zen',
      'hide',
      'fold',
      'collapse',
      'function calls',
      'tool calls',
      'thoughts',
      'steps',
      'quiet',
      'verbosity',
    ],
    anchor: A.chatDetail,
  },
  {
    key: 'fold-updates',
    label: 'Fold earlier updates',
    trail: ['Chat'],
    description:
      'A short reply to a background event folds once a newer reply to the same observer or kind of event replaces it.',
    keywords: [
      'collapse',
      'hide',
      'background',
      'observer',
      'waiting',
      'status',
    ],
    anchor: A.foldUpdates,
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
  {
    key: 'tell-device',
    label: TELL_DEVICE_TITLE,
    trail: ['Chat'],
    description: 'So that "here" means the device you write on.',
    keywords: ['device', 'here', 'computer', 'phone', 'privacy', 'sent from'],
    anchor: A.tellDevice,
    fallbackAnchor: A.chat,
  },
  {
    key: 'device-name',
    label: DEVICE_NAME_TITLE,
    trail: ['Chat'],
    description: 'What agents call the device you write on.',
    keywords: ['device', 'name', 'computer', 'phone', 'sent from'],
    anchor: A.deviceName,
    fallbackAnchor: A.chat,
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
      'idle',
      'cache',
      'when you return',
      'background',
    ],
    anchor: A.autocompact,
  },
]

/** Chat › Skills and servers, on a harness that can switch them. */
const TOOL_FIELDS: SettingsSearchField[] = [
  {
    key: 'tools',
    label: 'Skills and servers',
    trail: ['Chat'],
    description: 'Switch skills and MCP servers on or off.',
    keywords: ['skill', 'mcp', 'server', 'tools', 'disable', 'turn off'],
    anchor: A.tools,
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

/** Agents from the registry, on an engine with `acp-client::registry::install`. */
const REGISTRY_AGENT_FIELDS: SettingsSearchField[] = [
  {
    key: 'registry-agents',
    label: 'Agents from the registry',
    trail: [],
    description: 'Add, update and remove coding agents of the ACP registry.',
    keywords: ['agent', 'install', 'acp', 'registry', 'harness', 'update'],
    anchor: A.registryAgents,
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
      "Manual asks unless one of your rules allows the call. Auto also runs allowlisted functions. Both ask when a function's worker wants a person. Full still asks about what you list under Always ask me.",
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
  {
    key: 'always-ask',
    label: 'Always ask me',
    trail: ['Permissions'],
    description: 'Functions that wait for you, in every mode.',
    keywords: ['approval', 'approve', 'confirm', 'hold', 'always_ask'],
    anchor: A.alwaysAsk,
    fallbackAnchor: A.permissions,
  },
  {
    key: 'needs-no-human',
    label: "Ignore a worker's mark",
    trail: ['Permissions'],
    description: 'Functions whose worker says they need a person.',
    keywords: ['approval', 'ask', 'needs_human', 'needs_no_human'],
    anchor: A.needsNoHuman,
    fallbackAnchor: A.permissions,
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
    key: 'ask-project',
    label: 'Ask which project',
    trail: ['Workspace'],
    description: 'Whether a new chat asks which project it is for.',
    keywords: ['new chat', 'project', 'folder', 'last used', 'question'],
    anchor: A.askProject,
    fallbackAnchor: A.newChat,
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
    key: 'tab-limit',
    label: 'Tab limit',
    trail: ['Workspace'],
    description: 'The most tabs you can have open.',
    keywords: ['tabs', 'maximum'],
    anchor: A.tabLimit,
  },
  {
    key: 'shortcuts',
    label: 'Keyboard shortcuts',
    trail: ['Workspace'],
    description: 'See every key of the ADE, and choose your own.',
    keywords: ['keys', 'keybindings', 'hotkeys', 'chord', 'remap'],
    anchor: A.shortcuts,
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

/** What settings search knows about the Engines page. */
export const ENGINE_FIELDS: SettingsSearchField[] = [
  {
    key: 'add-engine',
    label: 'Add engine',
    trail: [],
    description: 'Connect to an engine on another machine or on iii Cloud.',
    keywords: ['connect', 'remote', 'cloud', 'environment', 'server'],
  },
  {
    key: 'engine-access',
    label: 'Address and access token',
    trail: [],
    keywords: ['url', 'port', 'websocket', 'token', 'sign in', 'namespace'],
  },
  {
    key: 'engine-look',
    label: 'Name and icon',
    trail: [],
    keywords: ['rename', 'laptop', 'desktop', 'server', 'pin'],
  },
]

/**
 * The General page's searchable fields; Harnesses, their agents, Permissions, Projects,
 * Session descriptions, Claude Code accounts, Skip permission prompts,
 * Auto-compact, Skills and servers and the notices only when they render.
 */
export function generalSearchFields(
  approvalGateAvailable: boolean,
  chat: {
    projects?: boolean
    descriptions?: boolean
    claudeAccounts?: boolean
    skipPermissions?: boolean
    worktrees?: boolean
    carryOn?: boolean
    nextPrompt?: boolean
    autocompact?: boolean
    tools?: boolean
    harnesses?: boolean
    newChats?: boolean
    registryAgents?: boolean
    repositories?: boolean
    notices?: boolean
    notifications?: boolean
    phoneNotices?: boolean
  } = {},
): SettingsSearchField[] {
  return [
    ...BASE_FIELDS,
    ...(chat.notices || chat.notifications ? NOTICE_FIELDS : BELL_FIELDS),
    ...(chat.notices ? CHAT_NOTICE_FIELDS : []),
    ...(chat.notifications ? SENT_FIELDS : []),
    ...(chat.notices && chat.phoneNotices ? PHONE_NOTICE_FIELDS : []),
    ...SOUND_AND_CHAT_FIELDS,
    ...(chat.harnesses ? HARNESS_FIELDS : []),
    ...(chat.newChats ? NEW_CHATS_FIELDS : []),
    ...(chat.registryAgents ? REGISTRY_AGENT_FIELDS : []),
    ...(chat.repositories ? REPOSITORY_FIELDS : []),
    ...(chat.projects ? PROJECT_FIELDS : []),
    ...(chat.descriptions ? DESCRIPTION_FIELDS : []),
    ...(chat.claudeAccounts ? CLAUDE_ACCOUNT_FIELDS : []),
    ...(chat.skipPermissions ? SKIP_PERMISSION_FIELDS : []),
    ...(chat.worktrees ? WORKTREE_FIELDS : []),
    ...(chat.carryOn ? CARRY_ON_FIELDS : []),
    ...(chat.nextPrompt ? NEXT_PROMPT_FIELDS : []),
    ...(chat.autocompact ? AUTOCOMPACT_FIELDS : []),
    ...(chat.tools ? TOOL_FIELDS : []),
    ...(approvalGateAvailable ? PERMISSION_FIELDS : []),
    ...TRAILING_FIELDS,
  ]
}
