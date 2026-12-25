<!-- Makes a key fit its text again. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, t } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import { run } from '../shared.svelte'

  const { place }: PartProps = $props()
  const api = useProject()

  function fix() {
    const { objects, view } = place.target
    const [file] = objects
    if (view == null || file === undefined) return
    run(api.call('material/entry/fix-key', { view, file, path: place.path }))
  }
</script>

<Button onclick={fix}>{t('MAT_Properties_Fix_Key')}</Button>
