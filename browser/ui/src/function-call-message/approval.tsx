import type { FunctionCallMessage, Host } from '@iii-dev/console-ui'
import { JsonHighlight } from '@iii-dev/console-ui'
import { useEffect, useState } from 'react'
import { z } from 'zod'

/**
 * What "Approve always" covers, for each call that waits for a person. The
 * console grants it for one function in one chat, whatever its arguments.
 */
const ALWAYS: Record<string, string> = {
  'browser::act': 'every click and all typing in this chat, on every page, also Send and Buy.',
  'browser::sessions::stop': 'this chat to close any tab.',
  'browser::clear-data': 'this chat to sign out of any site and delete what it stored.',
  'browser::clear-browser-data':
    'this chat to sign out of every site and delete everything the browser stored.',
  'browser::download::remove': 'this chat to delete any downloaded file.',
}

const summarySchema = z.object({ summary: z.string() })

function ApprovalView({ host, message }: { host: Host; message: FunctionCallMessage }) {
  const { functionId, input } = message
  const [summary, setSummary] = useState('Reading the page…')
  const leaf = functionId.replace('browser::', '').replaceAll('::', '-')
  useEffect(() => {
    let shown = true
    host.iii
      .call<unknown>(`browser::approval::${leaf}`, { arguments: input, again: true })
      .then((answer) => {
        if (shown) setSummary(summarySchema.parse(answer).summary)
      })
      .catch(() => {
        if (shown) setSummary("iii can't say which page this is for. Look at the tab before you allow it.")
      })
    return () => {
      shown = false
    }
  }, [host, input, leaf])
  return (
    <div className="br-ui-approval">
      <p className="br-ui-approval-what">{summary}</p>
      <p>“Approve always” allows {ALWAYS[functionId]}</p>
      <JsonHighlight code={JSON.stringify(input, null, 2) ?? 'null'} />
    </div>
  )
}

/** The card's body while a call waits; null leaves the console's own. */
export function renderApproval(host: Host, message: FunctionCallMessage): React.ReactNode | null {
  if (!message.pendingApproval || !Object.hasOwn(ALWAYS, message.functionId)) return null
  return <ApprovalView host={host} message={message} />
}
