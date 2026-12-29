// @vitest-environment jsdom

import type { FunctionCallMessage, Host } from '@iii-dev/console-ui'
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it, vi } from 'vitest'
import { createBrowserRenderer } from './index'
import { stepsRenderer } from './steps'

// Structural console components pass children (and MetaRow items) through
// so the rendered text is inspectable.
vi.mock('@iii-dev/console-ui', () => {
  const passthrough = ({
    children,
    className,
  }: {
    children?: React.ReactNode
    className?: string
  }) => <div className={className}>{children}</div>
  return {
    ActionLine: passthrough,
    Badge: ({ children, variant }: { children?: React.ReactNode; variant?: string }) => (
      <span data-variant={variant}>{children}</span>
    ),
    Button: 'button',
    Chip: passthrough,
    EmptyState: () => null,
    JsonHighlight: ({ code }: { code: string }) => <pre data-testid="raw-json">{code}</pre>,
    MetaRow: ({
      children,
      items,
    }: {
      children?: React.ReactNode
      items?: { label: string; value: string }[]
    }) => (
      <div>
        {items?.map((item) => (
          <span key={item.label}>
            {item.label}={item.value}
          </span>
        ))}
        {children}
      </div>
    ),
    Skeleton: () => null,
    Table: passthrough,
    TableBody: passthrough,
    TableCell: passthrough,
    TableRow: passthrough,
    TableViewport: passthrough,
  }
})

const renderer = createBrowserRenderer({} as Host)

function render(output: unknown, goal = 'File a Bug titled Login loop and save it.') {
  const message = {
    functionId: 'browser::run',
    input: { session_id: 'b54', goal },
    output,
    running: false,
  } as unknown as FunctionCallMessage
  return renderToStaticMarkup(<>{renderer.tryRender(message)}</>)
}

const page = { url: 'http://127.0.0.1:8766/', title: 'Tracker · Saved', elements: [{}, {}, {}] }

describe('browser::run card', () => {
  it('shows where the run ended, the goal, every step and the page it left', () => {
    const html = render({
      status: 'done',
      steps: [
        { operation: 'CLICK', ref: 'n9', label: 'Accept cookies', probability: 0.95, page_changed: true, judge_ms: 267 },
        { operation: 'SELECT', ref: 'n2', label: 'Type', option: 'Task', probability: 1, page_changed: true, judge_ms: 302 },
        { operation: 'CLICK', ref: 'n7', label: 'Save issue', probability: 0.5, page_changed: false, judge_ms: 226 },
      ],
      page,
      judge_requests: 4,
      elapsed_ms: 2358,
    })
    expect(html).toContain('steps=3')
    expect(html).toContain('judge=4 req')
    expect(html).toContain('time=2.4 s')
    expect(html).toContain('data-variant="ok"')
    expect(html).toContain('File a Bug titled Login loop and save it.')
    expect(html).toContain('Accept cookies')
    expect(html).toContain('select')
    expect(html).toContain('→ Task')
    expect(html).toContain('95% · 267 ms')
    expect(html).toContain('no change on the page')
    expect(html).toContain('Tracker · Saved')
    expect(html).toContain('3 controls')
    expect(html).toContain('session <span class="br-ui-call-sid">b54</span>')
    expect(html).not.toContain('raw-json')
  })

  it('flags a refused step, a missing text and an unavailable judge', () => {
    const html = render({
      status: 'needs_text',
      steps: [
        { operation: 'CLICK', label: 'Save', probability: 0.9, page_changed: false, judge_ms: 200, error: 'click on n7 refused: the element is covered by div#consent' },
      ],
      needs_text: { ref: 'n1', label: 'Title', input_keys: ['summary'] },
      page,
      judge_requests: 2,
      elapsed_ms: 900,
    })
    expect(html).toContain('data-variant="warn"')
    expect(html).toContain('needs text')
    expect(html).toContain('covered by div#consent')
    expect(html).toContain('no inputs key matched (summary)')
    const down = render({
      status: 'judge_unavailable',
      reason: 'judge unavailable: provider_unavailable',
      steps: [],
      page,
      judge_requests: 1,
      elapsed_ms: 12,
    })
    expect(down).toContain('judge unavailable: provider_unavailable')
    const loading = render({ ...{ status: 'max_steps', steps: [], judge_requests: 1, elapsed_ms: 9 }, page: { ...page, busy: true } })
    expect(loading).toContain('still loading')
  })

  it('leaves a payload that is not a run to the generic card', () => {
    const html = render({ unexpected: true })
    expect(html).not.toContain('steps=')
    expect(html).not.toContain('controls')
  })
})

describe('browser::steps row', () => {
  const input = {
    session_id: 'b2',
    steps: [
      { action: 'type', ref: 'n1', text: 'private-4711' },
      { action: 'select', ref: 'n2', option: 'Large' },
      { action: 'click', ref: 'n3', button: 'right', click_count: 2 },
      { action: 'press', key: 'Enter' },
    ],
  }
  const message: FunctionCallMessage = {
    id: 'call',
    role: 'function-call',
    createdAt: 1,
    functionId: 'browser::steps',
    input,
  }

  it('reveals each value and the raw request only while waiting for approval', async () => {
    const pending = { ...message, pendingApproval: true, running: false }
    const writeText = vi.fn().mockResolvedValue(undefined)
    vi.stubGlobal('navigator', { clipboard: { writeText } })
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
    const container = document.createElement('div')
    const root = createRoot(container)
    const button = (name: string) => {
      const found = [...container.querySelectorAll('button')].find(
        (b) => (b.getAttribute('aria-label') ?? b.textContent) === name,
      )
      if (!found) throw new Error(`Missing button: ${name}`)
      return found
    }
    try {
      const plan = { ...input, steps: [...input.steps, { action: 'type', text: 'second value' }] }
      const waiting = { ...pending, input: plan }
      await act(async () => root.render(stepsRenderer.tryRenderPreview?.(waiting)))
      expect(container.textContent).toMatch(/b2.*type.*n1.*12 characters.*select.*n2.*Large.*click.*n3.*right.*press.*Enter/)
      expect(container.innerHTML).not.toContain('private-4711')
      expect(button('Show text for step 1').type).toBe('button')
      await act(async () => button('Show text for step 1').click())
      expect(container.textContent).toContain('private-4711')
      expect(container.innerHTML).not.toContain('second value')
      await act(async () => button('Hide text for step 1').click())
      expect(container.innerHTML).not.toContain('private-4711')
      await act(async () => button('Show raw').click())
      expect(container.querySelector('pre')?.textContent).toBe(JSON.stringify(plan, null, 2))
      await act(async () => button('Copy request').click())
      expect(writeText).toHaveBeenCalledWith(JSON.stringify(plan, null, 2))
      await act(async () => button('Show text for step 5').click())

      const done = { ...waiting, pendingApproval: false, output: { ok: true, completed: ['typed 12 chars'] } }
      await act(async () => root.render(stepsRenderer.tryRender(done)))
      expect(container.textContent).toContain('text hidden')
      expect(container.innerHTML).not.toMatch(/private-4711|second value/)
      expect(container.querySelector('button')).toBeNull()
      for (const call of [
        done,
        { ...waiting, running: true },
        { ...waiting, output: { error: 'denied' } },
        { ...waiting, output: null },
        { ...waiting, resultEntryId: 'stopped' },
        message,
      ]) {
        expect(stepsRenderer.tryRenderPreview?.(call)).toBeNull()
      }
    } finally {
      act(() => root.unmount())
      vi.unstubAllGlobals()
    }
  })

  it('redacts the shared raw pane, streaming arguments and clipboard outside the preview', () => {
    const raw = stepsRenderer.redactRaw?.({ ...input, _streaming: 'private-4711' })
    expect(JSON.stringify(raw)).not.toContain('private-4711')
    expect(stepsRenderer.redactRaw?.(JSON.stringify(input))).toEqual(raw)
    expect(input.steps[0]?.text).toBe('private-4711')
    expect(stepsRenderer.rowSummary?.(message)?.subtitle).toBe('type → select → click → press')
  })

  it('distinguishes a failed action from the ones never sent', () => {
    const output = { ok: false, completed: ['typed 12 chars'], failed_step: 2, error: 'disabled', page }
    const call = { ...message, output }
    const html = renderToStaticMarkup(<>{stepsRenderer.tryRender(call)}</>)
    expect(html).toMatch(/typed 12 chars.*failed.*not run.*disabled.*Tracker/)
    expect(stepsRenderer.rowSummary?.(call)?.failed).toBe(true)
    expect(stepsRenderer.redactRaw?.(output)).toEqual(output)
  })
})
