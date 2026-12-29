import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it, vi } from 'vitest'
import { PermissionModeNotice } from './PermissionModeNotice'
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

  it('names no mode while it is not known', () => {
    const html = renderToStaticMarkup(
      <PermissionModePicker value={undefined} onChange={() => {}} />,
    )
    expect(html).toContain('Permissions')
    expect(html).not.toMatch(/Manual|Auto|Full/)
  })

  it('shows the icon of the mode, which a narrow composer shows alone', () => {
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

  it('names no mode while it loads', () => {
    const html = renderToStaticMarkup(
      <PermissionModePicker value="auto" onChange={() => {}} loading />,
    )
    expect(html).toContain('Loading')
    expect(html).not.toMatch(/>(Manual|Auto|Full)</)
    expect(html).not.toContain(GEAR)
    const page = renderToStaticMarkup(
      <PermissionModePickerPanel
        value={null}
        onChange={() => {}}
        onRequestFull={() => {}}
        disabled
      />,
    )
    expect(page).toContain('Manual')
    expect(page).not.toMatch(/checked(=|>)/)
  })

  it('says what became of a pick that did not take effect', () => {
    const say = (
      notice: Parameters<typeof PermissionModeNotice>[0]['notice'],
    ) =>
      renderToStaticMarkup(
        <PermissionModeNotice notice={notice} onDismiss={() => {}} />,
      )
    const refused = say({ kind: 'refused', reason: 'state is unavailable' })
    expect(refused).toContain('Permission mode not changed')
    expect(refused).toContain('state is unavailable')
    const lost = say({ kind: 'unanswered', asked: 'full' })
    expect(lost).toContain('not confirmed')
    expect(lost).toContain('Full may still take effect')
    expect(say({ kind: 'late', mode: 'full' })).toContain('is now Full')
  })
})
