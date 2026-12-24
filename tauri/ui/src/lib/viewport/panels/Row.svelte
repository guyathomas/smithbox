<!-- A name and what changes it. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { tooltip } from '$lib/kit'

  interface Props {
    label: string
    tip?: string
    children: Snippet
  }

  let { label, tip, children }: Props = $props()
</script>

<div class="row" {@attach tooltip(tip)}>
  <span class="name">{label}</span>
  <div class="value">{@render children()}</div>
</div>

<style>
  .row {
    display: grid;
    grid-template-columns: minmax(6rem, 1fr) 9rem;
    align-items: center;
    gap: 0.6rem;
  }

  .value {
    min-width: 0;
  }
</style>
