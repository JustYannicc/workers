import { useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { Switch } from '@/components/shadcn/switch'
import { soundEntries, useSounds } from '@/hooks/use-sounds'
import { playCompletionBell } from '@/lib/completion-bell'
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

  const change = ({ id, kind }: SoundSetting, on: boolean) => {
    setFailed(null)
    if (on && kind) PLAY[kind]()
    void setSound(soundEntries, id, on).catch(() => setFailed(id))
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
              onCheckedChange={(on) => change(ALL_SOUNDS, on)}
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
                    checked={isOn(setting, choices[setting.id])}
                    disabled={!all}
                    onCheckedChange={(on) => change(setting, on)}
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
