<!-- The context menu uses the type even with property attributes hidden. -->
<script lang="ts">
  import type { PartProps } from '$lib/props'
  const { data }: PartProps = $props()
  const field = $derived(data as { type: string; shown: boolean })
</script>

{#if field.shown}<span>{field.type}</span>{/if}

<style>
  span {
    color: var(--kit-muted);
    font-size: 0.9em;
    overflow-wrap: anywhere;
  }
</style>
