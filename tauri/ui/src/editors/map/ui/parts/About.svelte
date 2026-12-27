<!-- The name and the type that a field has in the file, if the settings show them. The menu of the row has them in any case. -->
<script lang="ts">
  import type { PartProps } from '$lib/props'
  import type { FieldAbout } from '../menus'

  const { data }: PartProps = $props()
  const { about } = $derived(data as FieldAbout)
</script>

{#if about}<span>{about}</span>{/if}

<style>
  span {
    width: 100%;
    color: var(--kit-muted);
    font-size: 0.9em;
    overflow-wrap: anywhere;
  }
</style>
