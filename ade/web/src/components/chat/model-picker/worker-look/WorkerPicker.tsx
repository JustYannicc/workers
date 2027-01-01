import {
  createContext,
  type ReactNode,
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import {
  ClickPiece,
  type PieceStyle,
  PiecesFrame,
} from '@/components/parts/pieces'
import { ErrorBoundary } from '@/components/ui/ErrorBoundary'
import { LiveRegion } from '@/components/ui/LiveRegion'
import { useMediaQuery } from '@/hooks/use-media-query'
import type { WorkerLookState } from '@/hooks/use-worker-look'
import { createHands, type Hands } from '@/lib/parts/hands'
import { ConsoleScope } from '@/lib/ui-scope'
import { cn } from '@/lib/utils'
import type { ModelPickerLookProps } from '@/types/injectable-ui'
import { HarnessMark } from '../../HarnessMark'
import { ModelMark } from '../../ModelMark'
import {
  modelNameFromId,
  providerForModel,
} from '../../model-picker-presentation'
import type { DockedModelPickerProps } from '../DockedModelPicker'
import { CLASSIC } from '../looks/classic'
import { ManageModelsOf } from '../ManageModelsOf'
import { ModelPickerProviderNotices } from '../ModelPickerProviderNotices'
import { PickerNote } from '../PickerNote'
import { getDisplayModelName } from '../providerIconUtils'
import { type TraitsSelectionInput, traitsSelection } from '../traits'
import { type Picker, usePicker } from '../use-picker'
import { ChosenLine } from './ChosenLine'
import {
  LOCKED,
  type LogoOf,
  optionsInWords,
  pieceName,
  toLook,
} from './to-look'

// viewport: phone chrome — the max-sm utilities here are the console's
// phone-vs-desktop presentation (sheet width), not pane layout; see
// viewport-breakpoint-conformance.test.ts.

interface Inside {
  picker: Picker
  logos: ReadonlyMap<string, LogoOf>
  hands: Hands
  /** Why the levels can't be changed, when a word in the prompt sets them. */
  note: string | null
  onSearchKey: (key: string) => boolean
}
const InsideContext = createContext<Inside | null>(null)

/* Always the same components, so a look draws again only for its own props. */

const Search: ModelPickerLookProps['Search'] = ({
  placeholder,
  className,
  style,
}) => {
  const inside = useContext(InsideContext)
  if (!inside) return null
  const { search } = inside.picker
  return (
    <input
      type="text"
      aria-label="Search models"
      autoComplete="off"
      spellCheck={false}
      className={className}
      style={style}
      ref={search.ref}
      placeholder={placeholder ?? search.placeholder}
      value={search.value}
      onChange={search.onChange}
      onKeyDown={(event) => {
        if (
          event.nativeEvent.isComposing ||
          !event.nativeEvent.isTrusted ||
          !inside.hands.hold(event.currentTarget)
        )
          return
        if (inside.onSearchKey(event.key)) event.preventDefault()
      }}
    />
  )
}

const Harness: ModelPickerLookProps['Harness'] = ({ id, ...look }) => (
  <ClickPiece name={pieceName('harness', id)} {...look} />
)
const Model: ModelPickerLookProps['Model'] = ({ id, ...look }) => (
  <ClickPiece name={pieceName('model', id)} {...look} />
)
const Star: ModelPickerLookProps['Star'] = ({ id, ...look }) => (
  <ClickPiece name={pieceName('star', id)} {...look} />
)
const Fold: ModelPickerLookProps['Fold'] = ({ id, ...look }) => (
  <ClickPiece name={pieceName('fold', id)} {...look} />
)
const Option: ModelPickerLookProps['Option'] = ({ id, value, ...look }) => (
  <ClickPiece name={pieceName('option', id, value)} {...look} />
)
const Manage = (look: PieceStyle) => (
  <ClickPiece name={pieceName('manage')} {...look} />
)
const Close = (look: PieceStyle) => (
  <ClickPiece name={pieceName('close')} {...look} />
)

const Logo: ModelPickerLookProps['Logo'] = ({ id, className }) => {
  const logo = useContext(InsideContext)?.logos.get(id)
  if (!logo) return null
  const size = cn('size-4', className)
  if ('harness' in logo)
    return <HarnessMark harness={logo.harness} className={size} />
  const { model } = logo
  return model.isFixed ? (
    <HarnessMark harness={model.entry.harness} className={size} />
  ) : (
    <ModelMark
      modelId={model.slug}
      modelLabel={model.name}
      providerId={model.maker ?? providerForModel(model.slug)}
      providerIconSvg={model.providerIcon}
      providerLabel={model.provider ?? model.entry.displayName}
      className={size}
    />
  )
}

/** The console's words on why something can't be done, with its buttons. */
const Notices = () => {
  const inside = useContext(InsideContext)
  if (!inside) return null
  const { picker, note } = inside
  const { setupEntries, onOpenProviderSetup } = picker.notices
  return (
    <ConsoleScope>
      {setupEntries.length > 0 ? (
        <ModelPickerProviderNotices
          setupEntries={setupEntries}
          onOpenProviderSetup={onOpenProviderSetup}
          isLoading={false}
          emptyLabel=""
        />
      ) : null}
      {note ? <PickerNote locked={note}>{null}</PickerNote> : null}
      {picker.foot}
    </ConsoleScope>
  )
}

const PIECES = {
  Search,
  Harness,
  Model,
  Star,
  Fold,
  Option,
  Logo,
  Notices,
  Manage,
  Close,
}

/**
 * The picker in a look a worker brings. It draws the area; the line under it is
 * the console's and says what is really chosen.
 */
export function WorkerPicker({
  look,
  traits: input,
  modelLabel,
  paidByUse = false,
  optionsDisabled = false,
  details,
  className,
  // What stands beside the levels in the console's own looks.
  effortColumn: _levels,
  footer: _footer,
  ...props
}: DockedModelPickerProps & {
  look: Extract<WorkerLookState<ModelPickerLookProps>, { is: 'drawn' }> | null
  traits: TraitsSelectionInput
}) {
  const picker = usePicker(props, { ...CLASSIC.look.list, shortcuts: false })
  const traits = traitsSelection(input)
  const [hands] = useState(createHands)
  const [isManaging, setIsManaging] = useState(false)
  const root = useRef<HTMLDivElement>(null)
  /** The person did something in here: the focus is where they want it. */
  const isTouched = useRef(false)
  const openedBy = useRef<Element | null>(null)
  const narrow = useMediaQuery('(max-width: 767px)')
  const isCoarse = useMediaQuery('(pointer: coarse)')
  const { harnesses, rows, options, acts, logos, others, note } = toLook(
    picker,
    traits,
    {
      locked: optionsDisabled,
      onClose: props.onRequestClose,
      onManage: () => {
        openedBy.current = document.activeElement
        setIsManaging(true)
      },
    },
  )
  const { searchInputRef } = props
  const isDrawn = look !== null
  // The popup opened before the look was there to take the focus, and may put
  // it on the first thing it finds, once more in the next frame.
  useEffect(() => {
    if (!isDrawn || isCoarse) return
    const start = () => {
      const { activeElement, body } = document
      const popup = root.current?.closest('[role="dialog"]')
      // Drawn late, when the person is somewhere else already.
      if (activeElement !== body && !popup?.contains(activeElement)) return
      const first =
        searchInputRef.current ??
        root.current?.querySelector<HTMLElement>('[data-piece][tabindex="0"]')
      if (first && !isTouched.current) hands.give(first)
    }
    start()
    const frame = requestAnimationFrame(start)
    return () => cancelAnimationFrame(frame)
  }, [isDrawn, isCoarse, searchInputRef, hands])
  // The window with all models gives the focus back to what opened it.
  useEffect(() => {
    const piece = openedBy.current
    if (isManaging || !(piece instanceof HTMLElement)) return
    openedBy.current = null
    const frame = requestAnimationFrame(() => hands.give(piece))
    return () => cancelAnimationFrame(frame)
  }, [isManaging, hands])

  const inside: Inside = {
    picker,
    logos,
    hands,
    note,
    onSearchKey: (key) => {
      if (key !== 'ArrowDown' && (key !== 'Enter' || !picker.isSearching))
        return false
      // To the first match, not into it: the look may not show which one an
      // Enter would pick.
      const first = searchInputRef.current
        ?.closest('[data-pieces-frame]')
        ?.querySelector<HTMLElement>('[data-piece="model"]')
      if (first) hands.give(first)
      return true
    },
  }
  const { Body } = look ?? {}
  const chosen = props.modelOptionsByInstance
    .get(props.activeInstanceId)
    ?.find(({ slug }) => slug === props.model)
  const name = chosen && getDisplayModelName(chosen)
  const harness = props.instanceEntries.find(
    ({ instanceId }) => instanceId === props.activeInstanceId,
  )
  return (
    <div
      ref={root}
      data-model-picker-docked
      onKeyDownCapture={() => {
        isTouched.current = true
      }}
      onPointerDownCapture={() => {
        isTouched.current = true
      }}
      data-picker-look="worker"
      className={cn(
        'flex min-h-0 max-w-full flex-col max-sm:w-full',
        className,
      )}
    >
      <LiveRegion announcement={picker.announcement} />
      <InsideContext.Provider value={inside}>
        {Body && look ? (
          <PiecesFrame
            scope={look.scope}
            acts={acts}
            hands={hands}
            className="flex max-h-120 min-h-24 min-w-80 flex-col overflow-y-auto overscroll-contain max-sm:max-h-none max-sm:min-w-0 max-sm:flex-1"
          >
            <ErrorBoundary fallback={() => <Broke onBroke={look.onBroke} />}>
              <Body
                harnesses={harnesses}
                rows={rows}
                options={options}
                model={name ?? null}
                searching={picker.isSearching}
                loading={picker.notices.isLoading}
                locked={picker.reasonForAll === null ? null : LOCKED}
                narrow={narrow}
                {...PIECES}
              />
            </ErrorBoundary>
          </PiecesFrame>
        ) : (
          <div aria-busy="true" className="min-h-100 min-w-80" />
        )}
      </InsideContext.Provider>
      <ChosenLine
        words={[
          harness?.displayName,
          // Its list may still be read.
          name ||
            (props.model ? modelNameFromId(props.model) : modelLabel) ||
            'No model',
          ...optionsInWords(traits, chosen?.capabilities?.optionDescriptors),
          paidByUse && 'paid by use',
        ]}
        others={others}
        traits={traits}
        disabled={optionsDisabled}
      >
        {details}
      </ChosenLine>
      {isManaging ? (
        <ManageModelsOf
          {...props}
          instanceId={picker.tab}
          Manage={CLASSIC.look.Manage}
          onClose={() => setIsManaging(false)}
        />
      ) : null}
    </div>
  )
}

/** Told before the hole is painted. */
function Broke({ onBroke }: { onBroke: () => void }): ReactNode {
  // biome-ignore lint/correctness/useExhaustiveDependencies: once, for the draw that threw.
  useLayoutEffect(() => onBroke(), [])
  return null
}
