<script lang="ts">
  import { Button, Checkbox, NumberField, Section, t } from '$lib/kit'
  import type { PreviewInfo, VariationAction } from '../../../bindings/ed-maptools/visibility'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import { numeric } from '../transform/shared'
  let { data }: { data: PreviewInfo } = $props()
  const { api, view } = useMaps()
  const v = (key: string, ...args: unknown[]) => t('MAP_Variant_' + key, ...args)
  let value = $state(0)
  let plus = $state(false)
  let row = $state(0)
  let busy = $state(false)
  async function apply(action: VariationAction) {
    if (busy) return
    busy = true
    try {
      await api.call('map/visibility/variation', {
        view: view.view,
        instance: data.instance,
        objects: data.selection,
        action,
      })
    } finally {
      busy = false
    }
  }
  function set(duplicate: boolean) {
    run(apply({ Set: { value, plus: data.plus && plus, duplicate } }))
  }
</script>

<Section title={v('Header')} tip={v('Header_TT')}>
  {#if !data.eligible}
    <p>{v('No_Selection')}</p>
  {:else}
    <div class="actions">
      <div class="field">
        <span>{v('Value')}</span>
        <NumberField
          label={v('Value')}
          target={data.instance}
          value={String(value)}
          oncommit={(text) => (value = numeric(text, true, -1))}
        />
      </div>
      {#if data.plus}
        <Checkbox checked={plus} tip={v('Also_Plus10_TT')} onchange={(next) => (plus = next)}>
          {v('Also_Plus10')}
        </Checkbox>
      {/if}
      <Button disabled={busy} tip={v('Set_TT', data.eligible)} onclick={() => set(false)}>{v('Set')}</Button>
      <Button disabled={busy} tip={v('Duplicate_TT', data.eligible)} onclick={() => set(true)}>{v('Duplicate')}</Button>
      {#if data.random}
        <div class="field">
          <span>{v('Random_Row')}</span>
          <NumberField
            label={v('Random_Row')}
            target={data.instance}
            value={String(row)}
            oncommit={(text) => (row = numeric(text, true))}
          />
        </div>
        <Button
          disabled={busy || (data.eligible !== 2 && v('Split_Needs_Two'))}
          tip={v('Split_Pair_TT')}
          onclick={() => run(apply({ Split: { row } }))}
        >
          {v('Split_Pair')}
        </Button>
      {/if}
    </div>
  {/if}
</Section>

<style>
  .actions {
    display: grid;
    gap: 0.42rem;
  }
  .field {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 0.45rem;
    align-items: center;
  }
</style>
