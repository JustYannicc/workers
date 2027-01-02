import { useEffect, useId, useState } from 'react'
import { Button } from '@/components/shadcn/button'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/shadcn/select'
import { Switch } from '@/components/shadcn/switch'
import { Textarea } from '@/components/shadcn/textarea'
import { usePart } from '@/hooks/use-part-choices'
import {
  canUseOwnCss,
  checkOwnCss,
  MAX_OWN_CSS,
  OWN_CSS_PLACES,
  ownCssIsKept,
  ownCssOf,
  saveOwnCss,
  useOwnCss,
  writeOwnCss,
} from '@/lib/own-css/own-css'
import { styleKind } from '@/lib/style/style-kind'
import { SettingsRow } from '../components/primitives'
import { GENERAL_ANCHOR } from '../lib/general-settings-index'

const EXAMPLE = `[data-own-css="reply"] {
  font-family: Georgia;
}
[data-own-css="reply"] h2 {
  color: var(--color-accent);
}`

const MOST_NAMED = 8

function Result({ css }: { css: string }) {
  const { count, leftOut } = checkOwnCss(css)
  const named = leftOut.slice(0, MOST_NAMED)
  const more = leftOut.length - named.length
  return (
    <>
      {count === 0
        ? 'Nothing in it works.'
        : `In use: ${count} ${count === 1 ? 'rule' : 'rules'}.`}
      {named.length > 0 ? (
        <>
          {' Left out:'}
          <ul className="mt-1 list-disc pl-5 text-xs">
            {named.map((one) => (
              <li key={one}>{one}</li>
            ))}
            {more > 0 ? <li>and {more} more</li> : null}
          </ul>
        </>
      ) : null}
    </>
  )
}

/** CSS typed in by hand, for this device and for the text of the chat only
 *  (see `lib/own-css`): for the style that is chosen, or for all of them. It
 *  counts once "Use it" is pressed. */
export function OwnCssRow({
  onDirtyChange,
}: {
  /** Settings ask before they leave a text that isn't in use yet. */
  onDirtyChange?: (dirty: boolean) => void
}) {
  const [prefs] = useOwnCss()
  const { offers, wanted } = usePart(styleKind)
  const [asked, setAsked] = useState<'one' | 'all' | null>(null)
  // By the style it is for, `''` for all: choosing another style, or looking
  // at the other text, loses none.
  const [drafts, setDrafts] = useState<Readonly<Record<string, string>>>({})
  const [full, setFull] = useState(false)
  const help = useId()
  const works = canUseOwnCss()
  const { on } = prefs
  // Until the person says which: the one that has a text.
  const forAll = asked
    ? asked === 'all'
    : prefs.css !== '' && !ownCssOf(prefs, wanted)
  const scope = forAll ? null : wanted
  const css = ownCssOf(prefs, scope)
  const draft = drafts[scope ?? '']
  const text = draft ?? css
  const changed = draft !== undefined && draft !== css
  const tooLong = text.length > MAX_OWN_CSS
  const unsaved = Object.entries(drafts).filter(
    ([key, one]) => one !== ownCssOf(prefs, key || null),
  )
  const dirty = unsaved.length > 0
  const title = offers.find(({ key }) => key === wanted)?.title ?? wanted
  const counts = { one: `Only with ${title}`, all: 'With every style' }
  const none = !prefs.css && Object.keys(prefs.styles).length === 0

  useEffect(() => {
    onDirtyChange?.(dirty)
    return () => onDirtyChange?.(false)
  }, [dirty, onDirtyChange])

  const edit = (next: string | null) =>
    setDrafts(({ [scope ?? '']: _, ...others }) =>
      next === null ? others : { ...others, [scope ?? '']: next },
    )
  const save = () => {
    saveOwnCss(scope, text)
    setFull(!ownCssIsKept())
    edit(null)
  }

  return (
    <SettingsRow
      id={GENERAL_ANCHOR.ownCss}
      layout="stacked"
      label="Your own CSS"
      description={
        works
          ? 'Part of a style, or on top of all of them: for the text of the chat and the list of chats. Approvals, questions and dialogs keep their look. Kept on this device.'
          : 'This browser is too old for it. It needs a newer version.'
      }
      control={
        <div className="flex w-full min-w-0 flex-col items-start gap-3">
          <span className="flex items-center gap-2 text-sm">
            <Switch
              aria-label="Your own CSS"
              checked={on && works}
              disabled={!works || (!on && none)}
              onCheckedChange={(next) => writeOwnCss({ on: next })}
            />
            {on && works ? 'On' : 'Off'}
          </span>
          <Select
            value={forAll ? 'all' : 'one'}
            onValueChange={(value) => setAsked(value as 'one' | 'all')}
            items={counts}
            disabled={!works}
          >
            <SelectTrigger aria-label="When your CSS counts">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="one">{counts.one}</SelectItem>
              <SelectItem value="all">{counts.all}</SelectItem>
            </SelectContent>
          </Select>
          <Textarea
            aria-label="CSS"
            aria-describedby={help}
            className="max-h-96 min-h-32"
            disabled={!works}
            aria-invalid={tooLong}
            placeholder={EXAMPLE}
            spellCheck={false}
            autoCapitalize="off"
            autoCorrect="off"
            value={text}
            onChange={(event) => edit(event.target.value)}
          />
          <div id={help} className="text-sm text-muted-foreground">
            It works in these places:
            <ul className="mt-1 list-disc pl-5">
              {Object.entries(OWN_CSS_PLACES).map(([place, what]) => (
                <li key={place}>
                  <code className="font-mono text-xs [overflow-wrap:anywhere]">
                    [data-own-css="{place}"]
                  </code>{' '}
                  {what}
                </li>
              ))}
            </ul>
          </div>
          <div className="flex flex-wrap gap-2">
            <Button
              type="button"
              variant="outline"
              disabled={!works || !changed || tooLong}
              focusableWhenDisabled
              onClick={save}
            >
              Use it
            </Button>
            <Button
              type="button"
              variant="ghost"
              disabled={!changed}
              focusableWhenDisabled
              onClick={() => edit(null)}
            >
              Undo changes
            </Button>
          </div>
          {/* Always there: a screen reader only hears a place it knows. */}
          <div
            aria-live="polite"
            className="w-full text-sm text-muted-foreground [overflow-wrap:anywhere]"
          >
            {tooLong
              ? `Too long: ${text.length.toLocaleString()} of ${MAX_OWN_CSS.toLocaleString()} characters.`
              : null}
            {works && on && css && !changed ? <Result css={css} /> : null}
            {full
              ? ' This browser had no room to keep it: it counts until you reload.'
              : null}
          </div>
        </div>
      }
    />
  )
}
