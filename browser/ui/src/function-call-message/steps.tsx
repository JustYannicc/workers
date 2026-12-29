import type { FunctionCallMessage, FunctionCallRenderer } from '@iii-dev/console-ui'
import { Badge, MetaRow, Table, TableBody, TableCell, TableRow, TableViewport } from '@iii-dev/console-ui'
import { z } from 'zod'
import { safeDecode, safeParseInput } from './parsers'
import { UrlLine } from './url-line'

// List only the fields that explain an action. Typed values never enter the view.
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
})
const request = z.object({ session_id: z.string(), steps: z.array(step).min(1).max(25) })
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

function render(message: FunctionCallMessage) {
  const req = safeParseInput(request, message.input)
  const res = safeDecode(result, message.output)
  if (!req || (!res && !message.running && !message.pendingApproval)) return null
  return (
    <div className="br-ui-call">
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
                <TableCell className="br-ui-break">{target(s)}</TableCell>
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
  tryRenderPreview: render,
  // The host also uses this for the raw request, the clipboard and the
  // streaming argument tail. Leave results (including page.text) alone.
  redactRaw(value) {
    if (!value || typeof value !== 'object' || !('steps' in value || '_streaming' in value)) return value
    return safeParseInput(request, value) ?? { steps: 'incomplete' }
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
