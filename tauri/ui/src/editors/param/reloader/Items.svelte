<script lang="ts">
  import { useProject } from '$lib/api'
  import { t } from '$lib/kit'
  import type { GiveItems } from '../../../bindings/ed-param/reloader'
  import Item from './Item.svelte'

  let { items, unavailable }: { items: GiveItems; unavailable: string | null } = $props()

  const api = useProject()
</script>

<div class="page">
  <p>{t('PARAM_Tools_ItemGib_Hint')}</p>
  {#if !items.hasParam}
    <p>{t('PARAM_Tools_ItemGib_Unsupported_Param', items.params.join(', '))}</p>
  {:else if !items.row}
    <p>{t('PARAM_Tools_ItemGib_No_Active_Row')}</p>
  {:else}
    <!-- What was chosen is for one row -->
    {#key `${api.id} ${items.row.row}`}<Item {items} row={items.row} {unavailable} />{/key}
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  p {
    margin: 0;
  }
</style>
