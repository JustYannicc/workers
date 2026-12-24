import { Button, Checkbox, Input, Markdown, SegmentedControl, Select, StatusPanel } from '@iii-dev/console-ui'
import { errorMessage } from '@iii-dev/console-ui/format'
import { useId, useState } from 'react'
import type { Api } from './api'
import { contentOf, type FormContent, type FormDraft, fieldHint, missingFields, soleChoice } from './forms'
import { ResultView } from './ResultView'
import { requiredText } from './schema-form'
import type { FormAction, FormAnswered, FormField, OpenForm } from './types'

const BOOLEAN = [
  { value: 'unset', label: 'Unset' },
  { value: 'true', label: 'True' },
  { value: 'false', label: 'False' },
]

interface Ended {
  id: string
  tool: string
  action: FormAction
  answered: FormAnswered
  ms: number
}

function Field({
  field,
  value,
  onChange,
  disabled,
}: {
  field: FormField
  value: string | string[] | undefined
  onChange: (next: string | string[]) => void
  disabled: boolean
}) {
  const id = useId()
  const hint = fieldHint(field)
  const text = typeof value === 'string' ? value : ''
  const chosen = Array.isArray(value) ? value : []
  const grouped = field.kind === 'choices' || field.kind === 'boolean'
  const control =
    field.kind === 'choice' ? (
      <Select
        id={id}
        value={text || undefined}
        options={field.options}
        onChange={onChange}
        placeholder="Choose"
        disabled={disabled}
      />
    ) : field.kind === 'choices' ? (
      field.options.map((option) => (
        <Checkbox
          key={option.value}
          label={option.label}
          aria-label={`${field.label}: ${option.label}`}
          checked={chosen.includes(option.value)}
          onChange={(event) =>
            onChange(
              event.target.checked ? [...chosen, option.value] : chosen.filter((picked) => picked !== option.value),
            )
          }
        />
      ))
    ) : field.kind === 'boolean' ? (
      <SegmentedControl
        variant="radio"
        aria-label={field.label}
        value={text || 'unset'}
        options={BOOLEAN}
        onChange={(next) => onChange(next === 'unset' ? '' : next)}
      />
    ) : (
      <Input
        id={id}
        value={text}
        inputMode={field.kind === 'string' ? undefined : 'decimal'}
        autoComplete="off"
        onChange={onChange}
      />
    )
  return (
    <div className="mcp-ui-field">
      <label className="mcp-ui-field-label" htmlFor={grouped ? undefined : id}>
        {field.label}
        {field.required ? null : <code>optional</code>}
      </label>
      {field.description ? <p className="mcp-ui-quiet-line">{field.description}</p> : null}
      {control}
      {hint ? <p className="mcp-ui-quiet-line">{hint}</p> : null}
    </div>
  )
}

/** One form a server waits on. Its texts are the server's: drawn as text or by the kit's Markdown, which runs no
 * HTML. A form that is one choice is answered by its buttons, none of them the default. */
function FormCard({ api, form, onEnded }: { api: Api; form: OpenForm; onEnded: (ended: Ended) => void }) {
  const [draft, setDraft] = useState<FormDraft>({})
  const [sending, setSending] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const sole = soleChoice(form)

  const send = async (action: FormAction, content: FormContent = {}) => {
    if (sending) return
    setSending(true)
    setError(null)
    const started = performance.now()
    try {
      const answered = await api.answerForm(form.id, action, content)
      onEnded({ id: form.id, tool: form.tool, action, answered, ms: performance.now() - started })
    } catch (err) {
      setError(errorMessage(err))
    } finally {
      setSending(false)
    }
  }
  const submit = () => {
    const missing = missingFields(form, draft)
    if (missing.length > 0) setError(requiredText(missing))
    else void send('accept', contentOf(form, draft))
  }

  return (
    <section className="mcp-ui-card" aria-label={`Form of ${form.tool}`} aria-busy={sending}>
      <div className="mcp-ui-card-head">
        <h3 className="mcp-ui-card-title">
          <code>{form.tool}</code>
        </h3>
        <span className="mcp-ui-quiet-line">
          {form.server} · expires {new Date(form.expires_at).toLocaleString()}
        </span>
      </div>
      <fieldset className="mcp-ui-fields" disabled={sending}>
        {form.parts.map((part) => (
          <div key={part.key} className="mcp-ui-fields">
            <Markdown className="mcp-ui-form-message">{part.message}</Markdown>
            {sole ? (
              <>
                <p className="mcp-ui-field-label">{sole.field.label}</p>
                {sole.field.description ? <p className="mcp-ui-quiet-line">{sole.field.description}</p> : null}
              </>
            ) : (
              part.fields.map((field) => (
                <Field
                  key={field.name}
                  field={field}
                  value={draft[part.key]?.[field.name]}
                  disabled={sending}
                  onChange={(next) => setDraft((d) => ({ ...d, [part.key]: { ...d[part.key], [field.name]: next } }))}
                />
              ))
            )}
          </div>
        ))}
        <div className="mcp-ui-run mcp-ui-form-actions">
          {sole ? (
            sole.field.options.map((option) => (
              <Button
                key={option.value}
                size="sm"
                variant="secondary"
                onClick={() => void send('accept', { [sole.part.key]: { [sole.field.name]: option.value } })}
              >
                {option.label}
              </Button>
            ))
          ) : (
            <Button size="sm" onClick={submit}>
              Send answer
            </Button>
          )}
          <Button size="sm" variant="ghost" onClick={() => void send('decline')}>
            Decline
          </Button>
        </div>
      </fieldset>
      {sending ? (
        <p className="mcp-ui-quiet-line" role="status">
          Sending…
        </p>
      ) : null}
      {error ? (
        <p className="mcp-ui-input-error" role="alert">
          {error}
        </p>
      ) : null}
    </section>
  )
}

function EndedCard({ ended }: { ended: Ended }) {
  const { answered, action, tool } = ended
  if (answered.outcome === 'unknown')
    return (
      <StatusPanel
        variant="warn"
        role="alert"
        headline={`${tool}: no answer came back`}
        detail={answered.message ?? undefined}
      />
    )
  if (answered.outcome === 'failed' && action !== 'accept')
    return (
      <StatusPanel variant="info" role="status" headline={`${tool}: declined`} detail={answered.message ?? undefined} />
    )
  return (
    <section className="mcp-ui-card" aria-label={`Outcome of ${tool}`}>
      <h3 className="mcp-ui-card-title">
        <code>{tool}</code>
      </h3>
      <ResultView
        result={answered.result}
        error={answered.outcome === 'failed' ? (answered.message ?? 'The call failed') : null}
        ms={ended.ms}
        running={false}
      />
    </section>
  )
}

/** The forms of one server that wait for a person, and how those answered here ended. */
export function FormsView({ api, forms, onAnswered }: { api: Api; forms: OpenForm[]; onAnswered: () => void }) {
  const [ended, setEnded] = useState<Ended[]>([])
  const over = new Set(ended.map((e) => e.id))
  const open = forms.filter((form) => !over.has(form.id))
  return (
    <div className="mcp-ui-detail mcp-ui-forms">
      {open.length === 0 && ended.length === 0 ? (
        <p className="mcp-ui-quiet-line">No form is waiting. Forms left open are lost when the worker restarts.</p>
      ) : null}
      {open.map((form) => (
        <FormCard
          key={form.id}
          api={api}
          form={form}
          onEnded={(end) => {
            setEnded((all) => [end, ...all])
            onAnswered()
          }}
        />
      ))}
      {ended
        .filter((end) => end.answered.outcome !== 'asked_again')
        .map((end) => (
          <EndedCard key={end.id} ended={end} />
        ))}
    </div>
  )
}
