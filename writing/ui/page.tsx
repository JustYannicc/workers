import type { ConfigFormProps, Host } from '@iii-dev/console-ui'
import { WritingForm } from './src/form'

export default function setup(host: Host) {
  host.configForms.register('writing', (props: ConfigFormProps) => <WritingForm {...props} iii={host.iii} />)
}
