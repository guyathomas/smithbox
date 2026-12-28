<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, EmptyState, ErrorPanel, t } from '$lib/kit'
  import { useMaps, isOf, run } from '../../map/ui/shared.svelte'
  import Variant from './Variant.svelte'

  const { view, api, shared } = useMaps()
  const selected = resource(() => api.call('map/variant/selected', view.view), {
    outdated: (e) =>
      isOf(e, api.id, view.view) || ((e.kind === 'doc-changed' || e.kind === 'files-changed') && e.project === api.id),
  })
  const current = $derived(selected.value)
  const makeNow = $derived(!!current?.model && shared.makeVariant[view.view] === current.model)
  $effect(() => {
    const index = view.view
    const model = shared.makeVariant[index]
    if (model && !selected.loading) {
      queueMicrotask(() => {
        if (shared.makeVariant[index] === model) delete shared.makeVariant[index]
      })
    }
  })
</script>

{#if selected.error}
  <ErrorPanel error={selected.error} onretry={selected.refresh} />
{:else if current?.model}
  <p>{t('MAP_VariantTool_Make_Selection', current.count, current.model)}</p>
  {#if current.choices.length}
    <p>{t('MAP_VariantTool_Make_Switch', current.original)}</p>
    <div class="choices">
      {#each current.choices as model (model)}
        <Button onclick={() => run(api.call('map/variant/switch', { selected: current, model }))}>
          {model === current.original ? t('MAP_VariantTool_Make_Switch_Source', model) : model}
        </Button>
      {/each}
    </div>
  {/if}
  <Variant editor="map" asset={current.model} view={view.view} {makeNow} onchange={selected.refresh} />
{:else if current}
  <EmptyState
    title={current.count ? t('MAP_VariantTool_Make_Several_Models', current.count) : t('MAP_VariantTool_Make_Select')}
  />
{/if}

<style>
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
  }
</style>
