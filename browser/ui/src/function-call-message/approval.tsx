import type { FunctionCallMessage, Host } from '@iii-dev/console-ui'
import { JsonHighlight } from '@iii-dev/console-ui'
import { useEffect, useState } from 'react'
import { z } from 'zod'

/**
 * What "Approve always" covers, for each call that waits for a person. The
 * gate keeps it for one function in one chat, whatever its arguments, until the
 * chat is deleted or the gate restarts. Deleting something is better asked every time,
 * which a deployment can set, and then the choice counts for this call alone.
 */
const ENDS = 'It ends when you delete this chat, or when the approval gate restarts.'
const EACH_TIME = '“Approve always” may allow just this one call: deleting can be set to ask every time.'
const ALWAYS: Record<string, string> = {
  'browser::act': `“Approve always” allows every click and all typing in this chat, on every page, also Send and Buy. ${ENDS}`,
  'browser::sessions::stop': `“Approve always” allows this chat to close any tab. ${ENDS}`,
  'browser::clear-data': EACH_TIME,
  'browser::clear-browser-data': EACH_TIME,
  'browser::download::remove': EACH_TIME,
}

const answerSchema = z.object({ summary: z.string(), needs_human: z.string().optional() })

/** What the call would do, and the sentence of a page that marked the control. */
export function Told({ summary, needs_human }: z.infer<typeof answerSchema>) {
  return (
    <>
      <p className="br-ui-approval-what">{summary}</p>
      {needs_human ? <p className="br-ui-approval-says">The page says: “{needs_human}”</p> : null}
    </>
  )
}

function ApprovalView({ host, message }: { host: Host; message: FunctionCallMessage }) {
  const { functionId, input } = message
  const [told, setTold] = useState<z.infer<typeof answerSchema>>({ summary: 'Reading the page…' })
  const leaf = functionId.replace('browser::', '').replaceAll('::', '-')
  useEffect(() => {
    let shown = true
    host.iii
      .call<unknown>(`browser::approval::${leaf}`, { arguments: input, again: true })
      .then((answer) => {
        if (shown) setTold(answerSchema.parse(answer))
      })
      .catch(() => {
        if (shown) setTold({ summary: "iii can't say which page this is for. Look at the tab before you allow it." })
      })
    return () => {
      shown = false
    }
  }, [host, input, leaf])
  return (
    <div className="br-ui-approval">
      <Told {...told} />
      <p>{ALWAYS[functionId]}</p>
      <JsonHighlight code={JSON.stringify(input, null, 2) ?? 'null'} />
    </div>
  )
}

/** The card's body while a call waits; null leaves the console's own. */
export function renderApproval(host: Host, message: FunctionCallMessage): React.ReactNode | null {
  if (!message.pendingApproval || !Object.hasOwn(ALWAYS, message.functionId)) return null
  return <ApprovalView host={host} message={message} />
}
