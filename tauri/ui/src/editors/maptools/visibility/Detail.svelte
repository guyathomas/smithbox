<script lang="ts">
  import { Button, Rows } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import type { Scan, Candidate } from '../../../bindings/ed-maptools/visibility'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import Toggle from '../transform/Toggle.svelte'
  import NumberSetting from '../transform/NumberSetting.svelte'
  import { label } from './shared'
  let { config }: { config: LiveSettings } = $props()
  const { api, view } = useMaps()
  let scan = $state.raw<Scan>()
  let busy = $state(false)
  let revision = 0
  const results = $derived(scan?.candidates ?? [])
  $effect(() => {
    const cfg = config.value
    void view.view
    void cfg?.Toolbar_LowDetail_Use_Naming
    void cfg?.Toolbar_LowDetail_Use_Density
    void cfg?.Toolbar_LowDetail_Max_Density
    void cfg?.Toolbar_LowDetail_Min_Size
    revision++
    scan = undefined
  })
  async function find() {
    busy = true
    const current = revision
    try {
      const found = await api.call('map/visibility/detail', view.view)
      if (current === revision) scan = found
    } finally {
      busy = false
    }
  }
  function apply(visible: boolean | null, entry?: Candidate) {
    if (!scan) return
    const objects = entry ? [entry.id] : results.map((r) => r.id)
    run(api.call('map/visibility/candidates', { view: view.view, instance: scan.instance, objects, visible }))
  }
  const display = (n: number) => (n > 1e10 ? '—' : n.toFixed(2))
</script>

<Toggle {config} field="Toolbar_LowDetail_Use_Naming" label={label('Naming')} />
<Toggle {config} field="Toolbar_LowDetail_Use_Density" label={label('Density')} />
{#if config.value?.Toolbar_LowDetail_Use_Density}
  <div class="fields">
    <span>{label('MaxDensity')}</span>
    <NumberSetting {config} field="Toolbar_LowDetail_Max_Density" min={0} label={label('MaxDensity')} />
    <span>{label('MinSize')}</span>
    <NumberSetting {config} field="Toolbar_LowDetail_Min_Size" min={0} label={label('MinSize')} />
  </div>
{/if}
<div class="line">
  <Button primary disabled={busy} onclick={() => run(find())}>{label('Scan')}</Button>
  <Button disabled={busy || !results.length} onclick={() => apply(true)}>{label('Show')}</Button>
  <Button disabled={busy || !results.length} onclick={() => apply(false)}>{label('Hide')}</Button>
  <Button disabled={busy || !results.length} onclick={() => apply(null)}>{label('Select')}</Button>
</div>
{#if scan}
  <span role="status">{label('Count', results.length, scan.unloaded)}</span>
  {#if results.length}
    <div class="results">
      <Rows count={results.length} rowHeight={2.4} key={(i) => results[i]!.id}>
        {#snippet row(i)}
          {#if results[i]}
            <Button
              plain
              tip={label(
                'Object',
                results[i].map,
                results[i].model,
                display(results[i].density),
                display(results[i].size),
              )}
              onclick={() => apply(null, results[i])}
            >
              {results[i].name} · {results[i].named ? label('Name') : ''}
              {results[i].sparse ? display(results[i].density) : ''}
            </Button>
          {/if}
        {/snippet}
      </Rows>
    </div>
  {/if}
{/if}

<style>
  .fields {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem;
  }
  .line {
    display: flex;
    gap: 0.3rem;
    flex-wrap: wrap;
  }
  .results {
    display: grid;
    height: 16rem;
    grid-template: minmax(0, 1fr) / minmax(0, 1fr);
  }
</style>
