// From T3 Code (MIT), see ade/NOTICE.
import { useState } from 'react'
import { findAction } from './allowed-actions'
import { EditButton } from './EditButton'
import { useItemActions } from './item-actions'
import { SaidText } from './SaidText'
import { Section } from './Section'
import { TextEditor } from './TextEditor'

/** Can be changed only where `edit` names it: never after a cut text. */
export function Description() {
  const { answer, busy, run } = useItemActions()
  const { body, can } = answer
  const [from, setFrom] = useState<string | null>(null)
  const edit = findAction(can, 'edit')
  const offered =
    edit?.needs?.some(({ field }) => field === 'body') &&
    body.markup === 'markdown' &&
    !body.cut
  return (
    <Section title="Description">
      {from !== null && edit && offered ? (
        <TextEditor
          value={from}
          label="Description"
          busy={!!busy}
          changed={body.value !== from}
          allowEmpty
          onCancel={() => setFrom(null)}
          onSave={(text) =>
            void run(edit, { body: text }).then(({ became }) => {
              if (became === 'done') setFrom(null)
            })
          }
        />
      ) : (
        <div className="group flex min-w-0 items-start gap-1">
          {body.value.trim() ? (
            <SaidText text={body} className="flex-1" />
          ) : (
            <p className="flex-1 text-xs text-ink-faint">
              There is no description.
            </p>
          )}
          <EditButton
            action={offered ? edit : undefined}
            label="Edit the description"
            onClick={() => setFrom(body.value)}
          />
        </div>
      )}
    </Section>
  )
}
