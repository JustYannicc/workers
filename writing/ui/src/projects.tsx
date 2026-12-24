import { Button, Selector, SettingsList, SettingsRow, SettingsSection } from '@iii-dev/console-ui'
import { useRef, useState } from 'react'
import { type Draft, Fold, ModelFields, TextField } from './fields'
import { KindCard } from './kinds'
import type { Kind, Project } from './live'
import { AS_USUAL } from './rules'
import { asObject, at, errorAt, type JsonObject, put, textAt } from './value'

const SCOPES = 'scopes'

/** The name callers send for a chat project. */
const scopeOf = (project: Project) => `project:${project.id}`

export function Projects({ kinds, projects, ...draft }: Draft & { kinds: Kind[]; projects: Project[] }) {
  const saved = Object.keys(asObject(at(draft.value, [SCOPES])))
  // Nothing is saved for a project without a setting, so its card would
  // disappear while the only one is being changed.
  const [kept, setKept] = useState<ReadonlySet<string>>(new Set())
  const [picked, setPicked] = useState<string>()
  const keep = (scope: string) => setKept((scopes) => new Set(scopes).add(scope))
  const shown = projects.filter((project) => saved.includes(scopeOf(project)) || kept.has(scopeOf(project)))
  const free = projects.filter((project) => !shown.includes(project))
  const others = saved.filter((scope) => !projects.some((project) => scopeOf(project) === scope))

  const change = (scope: string, next: JsonObject) => {
    keep(scope)
    draft.onChange(next)
  }
  const section = useRef<HTMLElement>(null)
  const remove = (scope: string) => {
    setKept((scopes) => new Set([...scopes].filter((other) => other !== scope)))
    draft.onChange(put(draft.value, [SCOPES, scope], undefined))
    // The pressed button goes too; the section keeps the focus.
    section.current?.focus()
  }

  return (
    <SettingsSection
      ref={section}
      title="Different in a project"
      description="What you change here counts only for texts of that project."
      data-field={SCOPES}
      tabIndex={-1}
    >
      {shown.map((project) => {
        const scope = scopeOf(project)
        return (
          <ProjectCard
            key={scope}
            {...draft}
            onChange={(next) => change(scope, next)}
            kinds={kinds}
            name={project.name}
            scope={scope}
            startOpen={picked === scope}
            onRemove={() => remove(scope)}
          />
        )
      })}
      {free.length > 0 ? (
        <Selector
          aria-label="Add a project"
          placeholder="Add a project"
          searchPlaceholder="Find a project"
          value={undefined}
          options={free.map((project) => ({ value: scopeOf(project), label: project.name }))}
          onChange={(scope) => {
            setPicked(scope)
            keep(scope)
          }}
        />
      ) : null}
      {projects.length === 0 ? <p className="writing-ui-quiet">You have no chat projects yet.</p> : null}
      {others.length > 0 ? (
        <SettingsList aria-label="Other places with their own settings">
          {others.map((scope) => (
            <SettingsRow
              key={scope}
              label={scope}
              description="Not one of your projects. It has its own settings, which this page can only remove."
              action={
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  aria-label={`Remove ${scope}`}
                  onClick={() => remove(scope)}
                >
                  Remove
                </Button>
              }
            />
          ))}
        </SettingsList>
      ) : null}
    </SettingsSection>
  )
}

function ProjectCard({
  kinds,
  name,
  scope,
  startOpen,
  onRemove,
  ...draft
}: Draft & { kinds: Kind[]; name: string; scope: string; startOpen: boolean; onRemove(): void }) {
  const base = [SCOPES, scope]
  return (
    <Fold title={name} startOpen={startOpen} wrong={errorAt(draft.errors, base) !== undefined}>
      {() => (
        <>
          <SettingsList className="writing-ui-inner">
            <ModelFields {...draft} base={base} empty={{ model: AS_USUAL, thinking: { label: AS_USUAL } }} />
            <TextField
              {...draft}
              label="Your style"
              path={[...base, 'style']}
              description="Replaces your usual style in this project."
              whenEmpty={textAt(draft.value, ['style'])}
            />
          </SettingsList>
          <div className="writing-ui-nested">
            {kinds.map((kind) => (
              <KindCard key={kind.id} {...draft} kind={kind} base={base} />
            ))}
            <Button type="button" variant="ghost" size="sm" className="writing-ui-remove" onClick={onRemove}>
              Remove what is different in {name}
            </Button>
          </div>
        </>
      )}
    </Fold>
  )
}
