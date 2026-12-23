<!-- A component that an editor added by name. -->
<script lang="ts">
  import { ApiError, type Cell, type PropertyRow } from '$lib/api'
  import { t } from '$lib/kit'
  import type { GridEdits } from './grid.svelte'
  import { findPart, type Place } from './parts'

  interface Props {
    name: string
    data: unknown
    row: PropertyRow
    cell: Cell
    place: Place
    grid: GridEdits
  }

  let { name, data, row, cell, place, grid }: Props = $props()

  const load = $derived(findPart(name))
</script>

{#if load}
  {#await load() then Part}
    <Part {data} {row} {cell} {place} edit={grid.edit} live={grid.live} cancel={grid.cancel} />
  {:catch error}
    <span class="kit-message" role="alert">{ApiError.from(error).message}</span>
  {/await}
{:else}
  <span class="none">{t('PROPS_Unknown_Part', name)}</span>
{/if}

<style>
  .none {
    color: var(--kit-muted);
  }
</style>
