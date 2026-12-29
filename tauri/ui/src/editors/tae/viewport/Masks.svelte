<script lang="ts">
  import { EmptyState, t } from '$lib/kit'
  import Masks from '$lib/preview/Masks.svelte'
  import { useTransport } from './transport.svelte'
  const current = useTransport()
  const picture = $derived(current.active?.picture)
</script>

{#if current.active && picture?.model}
  {const active = $derived(current.active)}
  {#key picture.model}
    <Masks model={picture.model} selected={picture.mask} onchange={(row) => active.choose({ kind: 'Mask', row })} />
  {/key}
{:else}
  <EmptyState title={t('MODEL_MaskToggler_No_Model')} />
{/if}
