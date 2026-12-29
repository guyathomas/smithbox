<script lang="ts">
  import { NumberField } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import { numeric, type Keys } from './shared'
  let {
    config,
    field,
    label,
    integer = false,
    min,
  }: {
    config: LiveSettings
    field: Keys<number>
    label: string
    integer?: boolean
    min?: number
  } = $props()
</script>

<NumberField
  {label}
  target={field}
  value={String(config.value?.[field] ?? 0)}
  oncommit={(text, target) => config.change({ [target]: numeric(text, integer, min) })}
/>
