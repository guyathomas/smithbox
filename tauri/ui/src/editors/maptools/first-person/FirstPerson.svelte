<script lang="ts">
  import { useMaps } from '../../map/ui/shared.svelte'
  import Session from './Session.svelte'
  const { view, shared } = useMaps()
</script>

{#key view.view}
  <Session view={view.view} walker={shared.walk(view.view)} />
{/key}
