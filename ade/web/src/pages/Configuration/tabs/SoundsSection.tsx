import { useState, useSyncExternalStore } from 'react'
import { Button } from '@/components/shadcn/button'
import { Switch } from '@/components/shadcn/switch'
import { soundEntries, useSounds } from '@/hooks/use-sounds'
import {
  loadCompletionBellEnabled,
  playCompletionBell,
  saveCompletionBellEnabled,
  subscribeCompletionBellPreference,
} from '@/lib/completion-bell'
import {
  ALL_SOUNDS,
  isOn,
  SOUND_KINDS,
  type SoundSetting,
  setSound,
} from '@/lib/sounds'
import { playUiSound } from '@/lib/ui-sounds'
import {
  SettingsList,
  SettingsRow,
  SettingsSection,
} from '../components/primitives'
import { GENERAL_ANCHOR } from '../lib/general-settings-index'

const ANCHOR = {
  clicks: GENERAL_ANCHOR.uiSounds,
  done: GENERAL_ANCHOR.completionBell,
} as const

/** What a kind sounds like, also while it is off. */
const PLAY = {
  clicks: () => playUiSound('switch', true),
  done: () => void playCompletionBell('completed', true),
} as const

/** Settings › General › Sounds: one switch for all, and one for each kind. */
export function SoundsSection() {
  const { choices } = useSounds()
  const [failed, setFailed] = useState<string | null>(null)
  const all = isOn(ALL_SOUNDS, choices[ALL_SOUNDS.id])
  // A device can be silent by itself: then the bell is off here.
  const deviceRings = useSyncExternalStore(
    subscribeCompletionBellPreference,
    loadCompletionBellEnabled,
    () => true,
  )
  const on = (setting: SoundSetting) =>
    isOn(setting, choices[setting.id]) &&
    (setting.kind !== 'done' || deviceRings)

  const change = ({ id, kind }: SoundSetting, next: boolean) => {
    setFailed(null)
    if (next && kind) PLAY[kind]()
    if (next && kind === 'done') saveCompletionBellEnabled(true)
    void setSound(soundEntries, id, next).catch(() => setFailed(id))
  }
  const text = ({ id, description }: SoundSetting) =>
    failed === id ? (
      <span role="alert">Couldn’t save this. Try again.</span>
    ) : (
      description
    )

  return (
    <SettingsSection id={GENERAL_ANCHOR.notifications} title="Sounds">
      <SettingsList>
        <SettingsRow
          id={GENERAL_ANCHOR.allSounds}
          label={ALL_SOUNDS.name}
          description={text(ALL_SOUNDS)}
          layout="inline"
          control={
            <Switch
              aria-label={ALL_SOUNDS.name}
              checked={all}
              onCheckedChange={(next) => change(ALL_SOUNDS, next)}
            />
          }
        />
        {SOUND_KINDS.map((setting) =>
          setting.kind ? (
            <SettingsRow
              key={setting.id}
              id={ANCHOR[setting.kind]}
              label={setting.name}
              description={text(setting)}
              layout="inline"
              control={
                <>
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    aria-label={`Play: ${setting.name}`}
                    onClick={PLAY[setting.kind]}
                  >
                    Play
                  </Button>
                  <Switch
                    aria-label={setting.name}
                    checked={on(setting)}
                    disabled={!all}
                    onCheckedChange={(next) => change(setting, next)}
                  />
                </>
              }
            />
          ) : null,
        )}
      </SettingsList>
    </SettingsSection>
  )
}
