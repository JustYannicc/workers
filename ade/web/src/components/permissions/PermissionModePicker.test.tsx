import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it, vi } from 'vitest'
import type { ModeSays } from '@/lib/backend/acp-options'
import { PermissionButton } from './PermissionButton'
import {
  PermissionModePicker,
  PermissionModePickerPanel,
} from './PermissionModePicker'

vi.mock('@/hooks/use-media-query', () => ({
  DESKTOP_POINTER_QUERY: '(hover: hover) and (pointer: fine)',
  useMediaQuery: () => false,
}))

const GEAR = 'Configure the Auto mode allowlist'

describe('PermissionModePicker', () => {
  it('shows the mode as a capitalised pill', () => {
    const html = renderToStaticMarkup(
      <PermissionModePicker value="manual" onChange={() => {}} />,
    )
    expect(html).toContain('Manual')
    expect(html).not.toContain(GEAR)
  })

  it('names workspace access on the picker, locked label and phone', () => {
    const says = { manualAcceptsEdits: true, manual: 'Codex can edit here.' }
    for (const lockedReason of [null, 'Locked']) {
      const html = renderToStaticMarkup(
        <PermissionModePicker
          value="manual"
          says={says}
          onChange={() => {}}
          lockedReason={lockedReason}
        />,
      )
      expect(html).toContain('Accept edits')
      expect(html).not.toContain('Manual')
    }
    const phone = renderToStaticMarkup(
      <PermissionButton mode="manual" says={says} named onOpen={() => {}} />,
    )
    expect(phone).toContain('Permissions: Accept edits')
    const panel = renderToStaticMarkup(
      <PermissionModePickerPanel
        value="manual"
        says={says}
        onChange={() => {}}
        onRequestFull={() => {}}
      />,
    )
    expect(panel).toContain('Accept edits')
    expect(panel).toContain(says.manual)
    expect(panel).not.toContain('Manual')
  })

  it('names no mode while it is not known', () => {
    const html = renderToStaticMarkup(
      <PermissionModePicker value={null} onChange={() => {}} />,
    )
    expect(html).toContain('Permissions')
    expect(html).not.toMatch(/Manual|Auto|Full/)
  })

  it('shows the icon of the mode', () => {
    const icon = (props: Partial<Parameters<typeof PermissionModePicker>[0]>) =>
      renderToStaticMarkup(
        <PermissionModePicker value="manual" onChange={() => {}} {...props} />,
      )
    expect(icon({})).toContain('data-iii-icon="shield"')
    expect(icon({ value: 'full' })).toContain('data-iii-icon="shield-off"')
    expect(icon({ loading: true })).toContain('data-iii-icon="shield-question"')
  })

  it('carries a gear to the allowlist only in Auto mode', () => {
    const html = renderToStaticMarkup(
      <PermissionModePicker value="auto" onChange={() => {}} />,
    )
    expect(html).toContain('Auto')
    expect(html).toContain(GEAR)
  })

  it('says what the modes mean for the agent', () => {
    const panel = (says?: ModeSays) =>
      renderToStaticMarkup(
        <PermissionModePickerPanel
          value="manual"
          onChange={() => {}}
          onRequestFull={() => {}}
          says={says}
        />,
      )
    expect(panel()).toContain('Asks before each function.')
    const says = 'Codex asks before it changes other files.'
    expect(panel({ manual: says })).toContain(says)
    expect(panel({ manual: says })).not.toContain('Asks before each function.')
    expect(panel({ auto: says })).not.toContain('the rest ask')
  })

  it('names the mode without a choice where this console may not change it', () => {
    const html = renderToStaticMarkup(
      <PermissionModePicker
        value="auto"
        onChange={() => {}}
        lockedReason="Not in the list."
      />,
    )
    expect(html).toContain('aria-label="approval mode: Auto, locked"')
    expect(html).not.toContain('combobox')
    expect(html).not.toContain(GEAR)

    const page = renderToStaticMarkup(
      <PermissionModePickerPanel
        value="auto"
        onChange={() => {}}
        onRequestFull={() => {}}
        lockedReason="Not in the list."
      />,
    )
    expect(page).toContain(
      'This console may not change the permission mode. Not in the list.',
    )
  })
})
