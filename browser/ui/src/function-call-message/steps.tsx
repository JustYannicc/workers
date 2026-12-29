import type { FunctionCallMessage, FunctionCallRenderer } from '@iii-dev/console-ui'
import {
  Badge,
  Button,
  JsonHighlight,
  MetaRow,
  Table,
  TableBody,
  TableCell,
  TableRow,
  TableViewport,
} from '@iii-dev/console-ui'
import { useCopyFlash } from '@iii-dev/console-ui/hooks'
import { useState } from 'react'
import { z } from 'zod'
import { safeDecode, safeParseInput } from './parsers'
import { UrlLine } from './url-line'

const step = z.object({
  action: z.string(),
  ref: z.string().nullish(),
  x: z.number().nullish(),
  y: z.number().nullish(),
  x2: z.number().nullish(),
  y2: z.number().nullish(),
  button: z.string().nullish(),
  click_count: z.number().nullish(),
  option: z.string().nullish(),
  key: z.string().nullish(),
  delta_x: z.number().nullish(),
  delta_y: z.number().nullish(),
  text: z.string().nullish(),
})
const request = z.object({ session_id: z.string(), steps: z.array(step).min(1).max(25) })
const redacted = request.extend({ steps: z.array(step.omit({ text: true })).min(1).max(25) })
const result = z.object({
  ok: z.boolean(),
  completed: z.array(z.string()),
  failed_step: z.number().optional(),
  error: z.string().optional(),
  page: z.object({ title: z.string(), url: z.string(), busy: z.boolean().optional() }).optional(),
})

function target(s: z.infer<typeof step>): string {
  const point = s.x != null && s.y != null ? `(${s.x}, ${s.y})` : ''
  const at = s.ref ?? point
  switch (s.action) {
    case 'type':
      return `${s.ref ?? 'focused field'} · text hidden`
    case 'press':
      return s.key ?? ''
    case 'select':
      return `${at} → ${s.option ?? ''}`
    case 'click':
      return `${at} · ${s.button ?? 'left'} × ${Math.max(1, Math.min(3, s.click_count ?? 1))}`
    case 'drag':
      return `${at} → (${s.x2}, ${s.y2})`
    case 'scroll':
      return `${at || 'page'} · (${s.delta_x ?? 0}, ${s.delta_y ?? (s.delta_x == null ? 600 : 0)}) px`
    default:
      return at
  }
}

function PendingText({ number, text }: { number: number; text: string }) {
  const [shown, setShown] = useState(false)
  const length = Array.from(text).length
  const action = shown ? 'Hide' : 'Show'
  return (
    <>
      {length} {length === 1 ? 'character' : 'characters'}{' '}
      <Button
        type="button"
        size="sm"
        variant="secondary"
        aria-expanded={shown}
        aria-label={`${action} text for step ${number}`}
        onClick={() => setShown(!shown)}
      >
        {action}
      </Button>
      {shown ? <div className="br-ui-prewrap">{text}</div> : null}
    </>
  )
}

// A custom preview replaces the console's request pane. Its shared raw
// redactor gets no approval state, so only this preview can offer the original.
function PendingRequest({ input }: { input: unknown }) {
  const [shown, setShown] = useState(false)
  const code = JSON.stringify(input, null, 2)
  const { copy, state } = useCopyFlash(code)
  return (
    <div>
      <Button
        type="button"
        size="sm"
        variant="secondary"
        aria-expanded={shown}
        onClick={() => setShown(!shown)}
      >
        {shown ? 'Hide raw' : 'Show raw'}
      </Button>
      {shown ? (
        <>
          <Button type="button" size="sm" variant="secondary" onClick={copy}>
            {state === 'copied' ? 'Copied' : state === 'failed' ? 'Copy failed' : 'Copy request'}
          </Button>
          <JsonHighlight code={code} wrap />
        </>
      ) : null}
    </div>
  )
}

function render(message: FunctionCallMessage, waiting = false) {
  const req = safeParseInput(request, message.input)
  const res = safeDecode(result, message.output)
  if (!req || (!res && !message.running && !message.pendingApproval)) return null
  return (
    <div key={message.id} className="br-ui-call">
      <MetaRow>
        <span className="br-ui-call-session">session {req.session_id}</span>
        {res ? <Badge variant={res.ok ? 'accent' : 'alert'}>{res.completed.length} of {req.steps.length} done</Badge> : null}
      </MetaRow>
      <TableViewport className="br-ui-scroll br-ui-table">
        <Table density="compact">
          <TableBody>
            {req.steps.map((s, i) => (
              <TableRow key={`${i}-${s.action}`}>
                <TableCell className="br-ui-dim br-ui-num br-ui-run-index">{i + 1}</TableCell>
                <TableCell className="br-ui-run-op">{s.action}</TableCell>
                <TableCell className="br-ui-break">
                  {waiting && s.action === 'type' && s.text != null ? (
                    <>
                      {s.ref ?? 'focused field'} · <PendingText number={i + 1} text={s.text} />
                    </>
                  ) : target(s)}
                </TableCell>
                {res ? (
                  <TableCell>
                    {res.completed[i] ?? (res.failed_step === i + 1 ? 'failed' : 'not run')}
                  </TableCell>
                ) : null}
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </TableViewport>
      {waiting ? <PendingRequest input={message.input} /> : null}
      {res?.error ? <div className="br-ui-warn br-ui-break">{res.error}</div> : null}
      {res?.page ? (
        <>
          <span className="br-ui-break">{res.page.title}{res.page.busy ? ' · still loading' : ''}</span>
          <UrlLine url={res.page.url} />
        </>
      ) : null}
    </div>
  )
}

export const stepsRenderer: FunctionCallRenderer = {
  id: 'browser/page.js#steps',
  isMatch: (id) => id === 'browser::steps',
  tryRender: render,
  tryRenderRunning: render,
  tryRenderPreview(message) {
    // A result can arrive before the approval notice is cleared.
    if (message.pendingApproval !== true || message.running || message.output !== undefined) return null
    if ('resultEntryId' in message && message.resultEntryId !== undefined) return null
    return render(message, true)
  },
  // The host also uses this for the raw request, the clipboard and the
  // streaming argument tail. Leave results (including page.text) alone.
  redactRaw(value) {
    if (typeof value === 'string' && value.includes('"steps"')) {
      try {
        value = JSON.parse(value)
      } catch {
        return { steps: 'incomplete' }
      }
    }
    if (!value || typeof value !== 'object' || !('steps' in value || '_streaming' in value)) return value
    return safeParseInput(redacted, value) ?? { steps: 'incomplete' }
  },
  rowSummary(message) {
    const req = safeParseInput(request, message.input)
    if (!req) return null
    const res = safeDecode(result, message.output)
    return {
      title: `Browser · ${req.steps.length} ${req.steps.length === 1 ? 'step' : 'steps'}`,
      subtitle: res?.error ?? req.steps.map((s) => s.action).join(' → '),
      failed: res?.ok === false,
    }
  },
}
