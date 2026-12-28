<script lang="ts">
  import { Checkbox } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import { run } from '../../map/ui/shared.svelte'
  import type { Keys } from './shared'
  let { config, field, label }: { config: LiveSettings; field: Keys<boolean>; label: string } = $props()
</script>

<Checkbox checked={!!config.value?.[field]} onchange={(v) => run(config.change({ [field]: v }))}>{label}</Checkbox>
