<script lang="ts">
  import { untrack } from 'svelte'
  import { Rows, Section, tooltip } from '$lib/kit'
  import type { ReleaseEntry } from '../../../bindings/ed-project/release'
  import { label, reason, size } from './contents'

  let {
    entries,
    excluded = false,
    prefix = '',
  }: { entries: ReleaseEntry[]; excluded?: boolean; prefix?: string } = $props()
  let open = $state(untrack(() => excluded))
  const title = $derived(label(excluded ? 'Excluded_List' : 'Included_List', entries.length))
</script>

{#snippet list()}
  {#if entries.length}
    <div role="table" aria-label={title} aria-rowcount={entries.length + 1} class={{ excluded }}>
      <div role="row" class="line header">
        <span role="columnheader">{label('Column_Path')}</span>
        <span role="columnheader">{label('Column_Size')}</span>
        {#if excluded}<span role="columnheader">{label('Column_Reason')}</span>{/if}
      </div>
      <div class="viewport" style:height={Math.min(entries.length * 2.1, 18) + 'rem'} role="rowgroup">
        <Rows count={entries.length} variable={entries}>
          {#snippet row(i)}
            {const entry = $derived(entries[i]!)}
            {const bytes = $derived(size(entry.size))}
            {const path = $derived(entry.relativePath)}
            <div role="row" aria-rowindex={i + 2} class="line kit-selectable">
              <span role="cell" {@attach tooltip(!excluded && prefix ? prefix + '/' + path : path)}>{path}</span>
              <span role="cell" class="bytes">
                {path.endsWith('/') ? label('Folder_Size', bytes, entry.fileCount) : bytes}
              </span>
              {#if excluded}<span role="cell">{reason(entry)}</span>{/if}
            </div>
          {/snippet}
        </Rows>
      </div>
    </div>
  {:else}
    <p>{label('List_Empty')}</p>
  {/if}
{/snippet}

<Section {title} bind:open>
  {#if open}{@render list()}{/if}
</Section>

<style>
  .line {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(6rem, 20%);
    column-gap: 0.8rem;
    align-items: start;
    padding: 0.32rem 0.5rem;
    overflow-wrap: anywhere;
  }
  .excluded .line {
    grid-template-columns: minmax(0, 1.6fr) minmax(6rem, 0.72fr) minmax(5rem, 1fr);
  }
  .header {
    font-weight: 600;
  }
  .line:hover,
  .header {
    background: var(--ImGui_Header);
  }
  .bytes {
    font-variant-numeric: tabular-nums;
  }
</style>
