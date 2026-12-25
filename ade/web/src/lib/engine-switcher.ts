/**
 * Whether this build offers the engine switcher — adding, switching and the
 * iii Cloud sign-in behind it. Our own server build sets
 * `VITE_ADE_ENGINE_SWITCHER=off`: it drives one engine, so the switcher is off
 * as a whole, UI AND code path. With it off `activeEngineId` is always the home
 * engine and `setActiveEngine` / `switchEngine` do nothing, so no stored
 * address, direct call or injected page script can move this page to another
 * engine; the Add-engine control (the only way to the cloud sign-in) is hidden.
 */

let override: boolean | null = null

export function engineSwitcherOn(): boolean {
  if (override !== null) return override
  return import.meta.env.VITE_ADE_ENGINE_SWITCHER !== 'off'
}

/** Tests force the flag; `null` restores the build's value. */
export function __setEngineSwitcherForTests(value: boolean | null): void {
  override = value
}
