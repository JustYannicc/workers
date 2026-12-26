// From T3 Code (MIT), see ade/NOTICE.
import { findAction } from './allowed-actions'
import { EditButton } from './EditButton'
import { DESCRIPTION, useEdit } from './edits'
import { descriptionField } from './files/actions'
import { useItemActions } from './item-actions'
import { SaidText } from './SaidText'
import { Section } from './Section'
import { TextEditor } from './TextEditor'

/** Can be changed only where `edit` names it: never after a cut text. */
export function Description() {
  const { answer, drafts, run } = useItemActions()
  const { body, can } = answer
  const { edit: typed, ...typing } = useEdit(drafts, DESCRIPTION)
  const edit = findAction(can, 'edit')
  const field = edit && descriptionField(edit)
  const offered = field && body.markup === 'markdown' && !body.cut
  return (
    <Section title="Description">
      {typed ? (
        <TextEditor
          {...typed}
          label="Description"
          now={body}
          edit={offered ? edit : undefined}
          allowEmpty
          onChange={typing.write}
          onCancel={typing.cancel}
          onSave={(edit, text) =>
            field &&
            void run(edit, { [field]: text }, undefined, () =>
              typing.saved(text),
            )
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
            onClick={() => typing.begin(body.value)}
          />
        </div>
      )}
    </Section>
  )
}
