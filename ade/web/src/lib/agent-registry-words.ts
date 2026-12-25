/** The words of installing an agent of the public ACP registry in the ADE. */

export const SECTION = 'Agents from the registry'
export const SECTION_ABOUT =
  'The ACP registry is a public list of coding agents. iii shows what would come and from where before it installs one.'
export const ADD_AGENT = 'Add an agent'

/** The one dialog for everything one can add. */
export const ADD = 'Add an agent or a provider'
export const WAITING = 'On this computer, not ready yet'
export const AGENTS = 'Agents'
export const PROVIDERS = 'Model providers, for iii’s own chats'
export const OWN_PROVIDERS = 'Those you have'
export const REST = 'More agents'
export function showRest(count: number): string {
  return `Show ${count} more from the ACP registry`
}

export const SEARCH = 'Search agents and providers…'
export const SEARCH_LABEL = 'Search agents and model providers'
export const SEARCHING = 'Reading the registry…'
export const NONE_TITLE = 'Nothing fits'
export const NONE_BODY = 'Try fewer or other words.'
export function more(count: number): string {
  return count === 1
    ? 'One more fits. Search for it by name.'
    : `${count} more fit. Search for one by name.`
}
export function oldList(date: string): string {
  return `This is the list of ${date}.`
}
export const UNREAD = 'The installed agents can’t be read right now.'
export const ADDED = 'Added'
export const HERE = 'Already here'

/** While npm lists the packages of one agent, or its publisher is asked. */
export function looking(npm: boolean): string {
  return npm
    ? 'Looking inside the package, nothing is started. This can take a few minutes.'
    : 'Asking the publisher about the download. Nothing is downloaded yet.'
}

/** While Install waits: the worker holds the page against today's. */
export function looksAgain(npm: boolean): string {
  return npm
    ? 'Checking that nothing changed since you looked. npm can take a few minutes for that.'
    : 'Checking that nothing changed since you looked.'
}

export function packages(count: number): string {
  return count === 1
    ? 'One package from npm’s registry'
    : `${count} packages from npm’s registry`
}
export const UNKNOWN_SIZE = 'The publisher doesn’t say'

export function doing(step: string): string {
  switch (step) {
    case 'downloading':
      return 'Downloading'
    case 'checking':
      return 'Checking what arrived'
    case 'starting':
      return 'Starting it once, to learn its models'
    default:
      return 'Installing'
  }
}
export const CLOSE_GOES_ON = 'You can close this window: the install goes on.'

export const UNSIGNED_TITLE = 'Nobody signed this program'
export function unsigned(name: string): string {
  return `macOS finds no signature on ${name}, so nobody vouches for who made it. It hasn’t started yet. Without an answer the install ends after 15 minutes.`
}
export const START_ANYWAY = 'Start it anyway'
export const DONT_START = 'Don’t start it'

export const KEPT_NOTHING = 'Nothing of it was kept.'
export function keptOld(version: string): string {
  return `${version} stays as it is.`
}

export function firstWaits(name: string): string {
  return `${name} was installed and started once. No chat uses it before you say so.`
}
export function nextWaits(next: string, now: string): string {
  return `${next} was installed and started once. Open chats take it with their next message. You can go back to ${now} at any time.`
}
export function takeLabel(next: string, now: string | null): string {
  return now ? `Switch to ${next}` : 'Use it in chats'
}
export function inChats(name: string): string {
  return `You can pick ${name} for a new chat now.`
}
export const NOT_READY =
  'Chats may use it now, but it isn’t ready. Its row under Harnesses follows how it is.'
export function signIn(name: string): string {
  return `${name} needs you to sign in first.`
}

export function removeTitle(name: string): string {
  return `Remove ${name}?`
}
export function removeBody(name: string, chats: number): string {
  const used =
    chats === 0
      ? 'Its chats stay readable.'
      : chats === 1
        ? 'One chat uses it and stays readable.'
        : `${chats} chats use it and stay readable.`
  return `iii stops ${name} and deletes its files. ${used} The agent’s own settings and sign-in stay on that computer.`
}
