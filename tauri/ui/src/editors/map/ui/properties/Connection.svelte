<script lang="ts">
  import { Button, tooltip } from '$lib/kit'
  import type { Candidate, ConnectionInfo, Stamp } from '../../../../bindings/ed-map/properties'
  import { run } from '../shared.svelte'
  import { l, useConnection } from './connection'
  import Destination from './Destination.svelte'

  let { info, stamp, map }: { info: ConnectionInfo; stamp: Stamp; map: string } = $props()
  const { from, apply, select } = useConnection()
  const destination = $derived(info.destination)
  const back = $derived(info.reciprocal)
  const on = $derived(info.collisionName || l('Its_Collision'))
  const over = $derived(info.targets > info.maxTargets || info.areas > info.maxAreas)
  let chosen = $state<number>()
  const picked = $derived(back?.candidates?.find((item) => item.object === chosen))

  function describe(candidate: Candidate) {
    return [
      candidate.name,
      candidate.overlap > 0
        ? l('Reciprocal_Overlaps', Math.round(candidate.overlap * 100))
        : l('Reciprocal_Gap', candidate.gap.toFixed(1)),
      candidate.linked ? l('Reciprocal_Linked') : '',
    ]
      .filter(Boolean)
      .join('  ')
  }
</script>

{#if destination}
  <Destination {destination} {stamp} />
  {#if destination.loaded === stamp.view}
    <Button
      tip={l('View_From_Here_TT', destination.name)}
      disabled={info.collision === null}
      onclick={() => run(from(stamp.view, stamp.object, stamp))}
    >
      {l('View_From_Here')}
    </Button>
  {/if}
{:else}
  <span class="warning">{l('No_Target')}</span>
{/if}
{#if !info.collisionName}
  <span class="warning">{l('No_Collision')}</span>
{:else if info.collision === null}
  <span class="warning">{l('Collision_Missing', info.collisionName)}</span>
{:else}
  <Button tip={l('Select_Collision_TT')} onclick={() => info.collision !== null && run(select(info.collision))}>
    {l('Select_Collision', info.collisionName)}
  </Button>
  {#if info.mismatch}
    <span class="warning">{l('Mismatch')}</span>
    <Button tip={l('Match_TT')} onclick={() => run(apply(stamp, { kind: 'Match' }))}>{l('Match')}</Button>
  {/if}
{/if}

{#if destination}
  <span>{info.groups ? l('Groups', info.groups, destination.name, on) : l('Groups_None', destination.name, on)}</span>
  {#if info.loadLevel !== null}
    <span class={{ warning: info.loadProblem }}>
      {l(info.loadProblem ? 'Load_Level_Bad' : 'Load_Level', info.loadLevel)}
    </span>
  {/if}
{/if}
<span>{info.gate}</span>
<span class={{ warning: over }} {@attach tooltip(l('Usage_TT'))}>
  {l('Usage', info.targets, info.maxTargets, info.areas, info.maxAreas)}
</span>

{#if destination && destination.loaded !== null && back}
  {const owner = $derived(destination.loaded)}
  {#if back.back.length}
    <span {@attach tooltip(l('Back_TT'))}>{l('Back', destination.name, back.back.length)}</span>
    {#each back.back as row (row.object)}
      <Button plain onclick={() => run(select(row.object, owner))}>{row.name}</Button>
    {/each}
  {:else}
    <span>{l('Back_None', destination.name)}</span>
  {/if}
  {#if info.collision !== null}
    <strong {@attach tooltip(l('Reciprocal_Header_TT', back.maxGap))}>
      {l('Reciprocal_Header', destination.name)}
    </strong>
    {#if !back.candidates}
      <span>{l('Reciprocal_No_Mesh', info.collisionName)}</span>
    {:else if !back.candidates.length}
      <span>{l('Reciprocal_None', destination.name, back.maxGap)}</span>
    {:else}
      {#each back.candidates as candidate (candidate.object)}
        <Button
          plain={chosen !== candidate.object}
          aria-pressed={chosen === candidate.object}
          tip={l('Reciprocal_Pick_TT')}
          onclick={() => (chosen = candidate.object)}
        >
          {describe(candidate)}
        </Button>
      {/each}
      <Button
        disabled={picked ? back.problem || false : l('Reciprocal_Need_Pick')}
        tip={l('Reciprocal_Create_TT', destination.name, map)}
        onclick={() => picked && run(apply(stamp, { kind: 'Return', collision: picked.object }))}
      >
        {picked ? l('Reciprocal_Create', picked.name) : l('Reciprocal_Create_None')}
      </Button>
      {#if picked}
        <Button
          disabled={!picked.hasGroups && l('Copy_Groups_None', picked.name)}
          tip={l('Copy_Groups_TT', picked.name, destination.name)}
          onclick={() => picked && run(apply(stamp, { kind: 'Copy', collision: picked.object }))}
        >
          {l('Copy_Groups', picked.name)}
        </Button>
      {/if}
    {/if}
  {/if}
{/if}

<style>
  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
