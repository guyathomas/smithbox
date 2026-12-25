<!-- The type of a field, if the settings show it. The menu of the row has it in any case. -->
<script lang="ts">
  import type { PartProps } from '$lib/props'
  import type { FieldType } from './shared.svelte'

  const { data }: PartProps = $props()
  const { type, shown } = $derived(data as FieldType)
</script>

{#if shown}<span>{type}</span>{/if}

<style>
  span {
    color: var(--kit-muted);
    font-size: 0.9em;
    overflow-wrap: anywhere;
  }
</style>
