/** The script last run in each project, in this browser. */
const KEY = 'iii-last-scripts'
const listeners = new Set<() => void>()

function read(): Record<string, unknown> {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(KEY) ?? '{}')
    return stored && typeof stored === 'object'
      ? (stored as Record<string, unknown>)
      : {}
  } catch {
    return {}
  }
}

export function lastScriptOf(projectId: string): string | undefined {
  const id = read()[projectId]
  return typeof id === 'string' ? id : undefined
}

export function rememberLastScript(projectId: string, scriptId: string): void {
  try {
    localStorage.setItem(
      KEY,
      JSON.stringify({ ...read(), [projectId]: scriptId }),
    )
  } catch {
    // The first one stays the main one.
  }
  for (const listener of listeners) listener()
}

export function subscribeLastScript(listener: () => void): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}
