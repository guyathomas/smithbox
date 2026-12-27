<!-- The entries of a part in the light atlases of its map (`LightAtlasLinkButtons`). -->
<script lang="ts">
  import { Button, t } from '$lib/kit'
  import type { PartProps } from '$lib/props'
  import { run, useMaps } from '../shared.svelte'

  const { data }: PartProps = $props()
  const { api, view, shared } = useMaps()
  const entries = $derived(data as { object: number; file: string | null; material: string }[])
</script>

<div class="entries">
  {#each entries as { object, file, material } (object)}
    <Button tip={t('MAP_Properties_Go_To_Atlas_Entry_TT')} onclick={() => run(shared.select(api, view.view, object))}>
      {entries.length > 1
        ? t('MAP_Properties_Go_To_Atlas_Entry_Of', file ?? '', material)
        : t('MAP_Properties_Go_To_Atlas_Entry')}
    </Button>
  {/each}
</div>

<style>
  .entries {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    width: 100%;
  }
</style>
