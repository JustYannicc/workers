import { describe, expect, it } from 'vitest'
import { GENERAL_ANCHOR, generalSearchFields } from './general-settings-index'
import {
  hashForSettingsPage,
  SETTINGS_PAGE_LABELS,
  type SettingsPageId,
  settingsPageFromHash,
  settingsPageOfAnchors,
  settingsPageOfField,
} from './settings-pages'

describe('the pages of Settings', () => {
  it('have an address each, and none takes the workers route', () => {
    for (const id of Object.keys(SETTINGS_PAGE_LABELS) as SettingsPageId[]) {
      const hash = hashForSettingsPage(id)
      expect(settingsPageFromHash(hash)).toBe(id)
      expect(hash).not.toBe('#/configuration/workers')
    }
    expect(settingsPageFromHash('#/configuration/nonsense')).toBe('general')
  })

  it('send a search hit and a link from elsewhere to the same page', () => {
    const everything = generalSearchFields(true, {
      projects: true,
      descriptions: true,
      claudeAccounts: true,
      skipPermissions: true,
      autocompact: true,
      harnesses: true,
    })
    for (const field of everything)
      expect(settingsPageOfField(field)).toBe(
        settingsPageOfAnchors([field.anchor ?? '']),
      )
  })

  it('find a row nobody placed by its section, else on General', () => {
    expect(
      settingsPageOfField({ label: 'Contrast', trail: ['Appearance'] }),
    ).toBe('appearance')
    expect(settingsPageOfField({ label: 'New', trail: ['New'] })).toBe(
      'general',
    )
    expect(settingsPageOfAnchors(['gone', GENERAL_ANCHOR.sendKey])).toBe('chat')
  })
})
