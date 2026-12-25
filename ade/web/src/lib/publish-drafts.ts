/**
 * What somebody typed for a commit or a pull request, by checkout, until it
 * was used: a dialog closed by accident, or a run that stopped, loses nothing.
 */
export interface PublishDraft {
  message: string
  title: string
  body: string
}

const KEY = 'iii-publish-drafts'
const EMPTY: PublishDraft = { message: '', title: '', body: '' }

function read(): Record<string, PublishDraft> {
  try {
    return JSON.parse(sessionStorage.getItem(KEY) ?? '{}')
  } catch {
    return {}
  }
}

export function publishDraftOf(root: string): PublishDraft {
  return { ...EMPTY, ...read()[root] }
}

export function keepPublishDraft(root: string, draft?: PublishDraft): void {
  const { [root]: _old, ...others } = read()
  try {
    sessionStorage.setItem(
      KEY,
      JSON.stringify(draft ? { ...others, [root]: draft } : others),
    )
  } catch {
    // It lives as long as the dialog is open.
  }
}
