import { RotateCcw } from '@iii-workers/icons'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/shadcn/select'
import { Slider } from '@/components/shadcn/slider'
import { IconButton } from '@/components/ui/IconButton'
import {
  type AppearancePrefs,
  type ChatWidth,
  type Contrast,
  DEFAULT_APPEARANCE,
  MAX_PANEL_MS,
  PANEL_MS_STEP,
  useAppearance,
  writeAppearance,
} from '@/lib/appearance-prefs'
import { MAX_GLASS } from '@/lib/theme/glass'
import { SettingsRow } from '../components/primitives'
import { GENERAL_ANCHOR } from '../lib/general-settings-index'

const CONTRASTS: { value: Contrast; label: string }[] = [
  { value: 'system', label: 'System' },
  { value: 'softer', label: 'Softer' },
  { value: 'standard', label: 'Standard' },
  { value: 'more', label: 'More' },
]

const CHAT_WIDTHS: { value: ChatWidth; label: string }[] = [
  { value: 'comfortable', label: 'Comfortable' },
  { value: 'wide', label: 'Wide' },
  { value: 'full', label: 'Full' },
]

const speedText = (ms: number) => (ms === 0 ? 'Off' : `${ms} ms`)
const glassText = (share: number) => (share === 0 ? 'Solid' : `${share} %`)

/** Back to iii's own value; there only while something else is chosen. */
function ResetButton({
  label,
  field,
  value,
}: {
  label: string
  field: keyof AppearancePrefs
  value: AppearancePrefs[keyof AppearancePrefs]
}) {
  if (value === DEFAULT_APPEARANCE[field]) return null
  return (
    <IconButton
      label={`Reset ${label}`}
      onClick={() => writeAppearance({ [field]: DEFAULT_APPEARANCE[field] })}
    >
      <RotateCcw aria-hidden />
    </IconButton>
  )
}

function ChoiceRow<K extends 'chatWidth' | 'contrast'>({
  field,
  label,
  description,
  items,
  value,
}: {
  field: K
  label: string
  description: string
  items: { value: AppearancePrefs[K]; label: string }[]
  value: AppearancePrefs[K]
}) {
  return (
    <SettingsRow
      id={GENERAL_ANCHOR[field]}
      label={label}
      description={description}
      control={
        <div className="flex items-center gap-2">
          <ResetButton
            label={label.toLowerCase()}
            field={field}
            value={value}
          />
          <Select<AppearancePrefs[K]>
            items={items}
            value={value}
            onValueChange={(next) => {
              if (next) writeAppearance({ [field]: next })
            }}
          >
            <SelectTrigger aria-label={label} className="min-w-40">
              <SelectValue />
            </SelectTrigger>
            <SelectContent align="end">
              {items.map((item) => (
                <SelectItem key={item.value} value={item.value}>
                  {item.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      }
    />
  )
}

function SliderRow({
  field,
  label,
  description,
  max,
  step,
  value,
  text,
}: {
  field: 'panelMs' | 'glass'
  label: string
  description: string
  max: number
  step: number
  value: number
  /** The value in words. */
  text: (value: number) => string
}) {
  return (
    <SettingsRow
      id={GENERAL_ANCHOR[field === 'glass' ? 'glass' : 'panelSpeed']}
      label={label}
      description={description}
      control={
        <div className="flex items-center gap-2">
          <ResetButton
            label={label.toLowerCase()}
            field={field}
            value={value}
          />
          {/* The slider fills its place, whatever width it is given. */}
          <div className="w-32 shrink-0">
            <Slider
              aria-label={label}
              value={[value]}
              min={0}
              max={max}
              step={step}
              largeStep={step * 5}
              getAriaValueText={(_, now) => text(now)}
              onValueChange={(next) =>
                writeAppearance({
                  [field]: Array.isArray(next) ? next[0] : next,
                })
              }
            />
          </div>
          <output className="w-14 text-right text-sm tabular-nums text-muted-foreground">
            {text(value)}
          </output>
        </div>
      }
    />
  )
}

/** Contrast, chat width, panel speed and glass: this device's, like the theme. */
export function AppearanceRows() {
  const [{ chatWidth, contrast, panelMs, glass }] = useAppearance()
  return (
    <>
      <ChoiceRow
        field="contrast"
        label="Contrast"
        description="System follows your device."
        items={CONTRASTS}
        value={contrast}
      />
      <ChoiceRow
        field="chatWidth"
        label="Chat width"
        description="How wide messages and the composer can grow."
        items={CHAT_WIDTHS}
        value={chatWidth}
      />
      <SliderRow
        field="panelMs"
        label="Panel animation"
        description="How long panels take to open. Always off when your device asks for less motion."
        max={MAX_PANEL_MS}
        step={PANEL_MS_STEP}
        value={panelMs}
        text={speedText}
      />
      <SliderRow
        field="glass"
        label="See-through menus"
        description="How much of the page shines through a menu. Always solid with more contrast, or when your device asks for less transparency."
        max={MAX_GLASS}
        step={5}
        value={glass}
        text={glassText}
      />
    </>
  )
}
