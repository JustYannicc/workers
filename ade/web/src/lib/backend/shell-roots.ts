/**
 * Read-only peek at the folders the IDE is limited to
 * (`ide::configuration-id` → `configuration::get` → `value.fs.host_roots`), for the
 * filesystem-access management dialog's "folders the IDE opens" group.
 * Editing happens on the existing configuration editor
 * for the resolved entry — this is read-only here on purpose.
 */

import { resolveConfigurationId } from '@iii-dev/console-ui/configuration'
import { getIiiClient } from '@/lib/iii-client'

interface ShellConfigValue {
  fs?: { host_roots?: unknown }
}

interface GetConfigResponse {
  value?: ShellConfigValue
}

/** An empty list is no limit; `null` when the settings could not be read. */
export async function getShellHostRoots(): Promise<string[] | null> {
  try {
    const client = await getIiiClient()
    const res = await client.call<GetConfigResponse>('configuration::get', {
      id: await resolveConfigurationId(client, 'ide'),
      raw: false,
    })
    const roots = res?.value?.fs?.host_roots
    return Array.isArray(roots)
      ? roots.filter((r): r is string => typeof r === 'string')
      : []
  } catch {
    return null
  }
}
