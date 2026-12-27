<!-- Select All by conditions, from the menu of an object or its key (`SelectAllAction.cs`). -->
<script lang="ts">
  import { Dialog, t } from '$lib/kit'
  import { useMaps } from '../ui/shared.svelte'
  import Matching from './Matching.svelte'
  import { choicesOf } from './state.svelte'

  let { onclose }: { onclose: () => void } = $props()

  const { api, view } = useMaps()
  let open = $state(true)
  $effect(() => {
    if (!open) onclose()
  })

  async function apply() {
    const { inputs, any } = choicesOf(api.id, view.view)
    await api.call('map/selection/matching', { view: view.view, inputs, any })
  }
</script>

<Dialog bind:open title={t('MAPSEL_Select_All')} apply={t('MAPSEL_Select')} width={36} onapply={apply}>
  <div class="inputs">
    <p>{t('MAPSEL_By_Matching_TT')}</p>
    <Matching />
  </div>
</Dialog>

<style>
  .inputs {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  p {
    margin: 0;
  }
</style>
