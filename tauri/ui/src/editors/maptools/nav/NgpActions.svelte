<script lang="ts">
  import { Button, Checkbox, RangeField, Section } from '$lib/kit'
  import type { NgpAction } from '../../../bindings/ed-maptools/nav'
  import { c, tip, type Panel } from './state.svelte'
  const { page, send, tab }: Pick<Panel, 'page' | 'send'> & { tab: 'Models' | 'FaceData' | 'Check' } = $props()
  const data = $derived(page.ngp)
  const pending = $derived(page.pending.length > 0)
  const selection = $derived(data?.selection ?? [])
  const ledge = $derived(data?.ledge)
  const act = (edit: NgpAction) => send({ kind: 'Ngp', edit })
  let margin = $state(0.5)
  let slope = $state(50)
  let picked = $state(false)
  let run = $state(0.5)
  let highest = $state(30)
  let ladder = $state(true)
  let drop = $state(true)
  let under = $state(true)
  let steep = $state(true)
</script>

{#if data && tab === 'Check'}
  <Section title={c('Ngp_Rebuild_Header')} tip={tip('Ngp_Rebuild_Header')}>
    <div class="actions">
      <Button
        disabled={pending || !page.inspector}
        tip={tip('Ngp_Rebuild_Picked')}
        onclick={() => act({ kind: 'Rebuild', picked: true })}
      >
        {c('Ngp_Rebuild_Picked')}
      </Button>
      <Button disabled={pending} tip={tip('Ngp_Rebuild_All')} onclick={() => act({ kind: 'Rebuild', picked: false })}>
        {c('Ngp_Rebuild_All')}
      </Button>
    </div>
  </Section>
{:else if data && tab === 'FaceData'}
  <Section title={c('Ngp_Under_Header')} tip={tip('Ngp_Under_Header')} bind:open={under}>
    {#if under}
      <p>{c('Ngp_Under_Selected', data.bounds)}</p>
      <RangeField
        label={c('Ngp_Under_Margin_TT')}
        range={{ min: 0, max: 10, perUnit: 100 }}
        bare
        value={margin}
        onchange={(v) => (margin = v)}
      />
      <Button
        disabled={!data.bounds}
        tip={tip('Ngp_Under_Paint')}
        onclick={() => act({ kind: 'Under', selection, margin })}
      >
        {c('Ngp_Under_Paint')}
      </Button>
    {/if}
  </Section>
  <Section title={c('Ngp_Steep_Header')} tip={tip('Ngp_Steep_Header')} bind:open={steep}>
    {#if steep}
      <RangeField
        label={c('Ngp_Steep_Slope')}
        range={{ min: 20, max: 89, perUnit: 1 }}
        value={slope}
        onchange={(v) => (slope = v)}
      />
      <Checkbox checked={picked} tip={tip('Ngp_Steep_Only_Picked')} onchange={(v) => (picked = v)}>
        {c('Ngp_Steep_Only_Picked')}
      </Checkbox>
      <Button
        disabled={picked && !page.inspector}
        tip={tip('Ngp_Steep_Mark')}
        onclick={() => act({ kind: 'Steep', picked, slope })}
      >
        {c('Ngp_Steep_Mark')}
      </Button>
    {/if}
  </Section>
{:else if data}
  {#if pending}<p class="warn">{c('Ngp_Strips_Pending')}</p>{/if}
  <Section title={c('Ngp_Ladder_Header')} tip={tip('Ngp_Ladder_Header')} bind:open={ladder}>
    {#if ladder}
      <p>{c('Ngp_Ladder_Selected', data.ladders.length)}</p>
      {#each data.ladders as l}
        <p>{c('Ngp_Ladder_Source', l.name, l.model, l.height.toFixed(2))}</p>
        {#if !l.ladder}<p class="warn">{c('Ngp_Ladder_Not_Ladder_Model', l.name)}</p>{/if}
      {:else}
        <p>{c('Ngp_Ladder_Select')}</p>
      {/each}
      <Button
        disabled={pending || !data.ladders.length}
        tip={tip('Ngp_Ladder_Add')}
        onclick={() => act({ kind: 'Ladders', selection })}
      >
        {c('Ngp_Ladder_Add')}
      </Button>
    {/if}
  </Section>
  <Section title={c('Ngp_Drop_Header')} tip={tip('Ngp_Drop_Header')} bind:open={drop}>
    {#if drop}
      {#if ledge}
        <p>{c('Ngp_Drop_Ledge', ledge[0], page.items[ledge[0]]?.label, ledge[3].toFixed(2))}</p>
      {:else}
        <p>{c('Ngp_Drop_Pick')}</p>
      {/if}
      <RangeField
        label={c('Ngp_Drop_Run')}
        range={{ min: 0, max: 5, perUnit: 100 }}
        value={run}
        onchange={(v) => (run = v)}
      />
      <RangeField
        label={c('Ngp_Drop_Max')}
        range={{ min: 1, max: 200, perUnit: 10 }}
        value={highest}
        onchange={(v) => (highest = v)}
      />
      <Button
        disabled={pending || !ledge}
        tip={tip('Ngp_Drop_Add')}
        onclick={() => act({ kind: 'Drop', run, highest })}
      >
        {c('Ngp_Drop_Add')}
      </Button>
    {/if}
  </Section>
{/if}
