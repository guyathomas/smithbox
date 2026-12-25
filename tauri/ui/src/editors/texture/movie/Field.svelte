<!-- A row of the properties: what it is, and its field or text. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { tooltip } from '$lib/kit'

  let { label, tip, children }: { label: string; tip?: string; children: Snippet } = $props()
</script>

<span class="name" {@attach tooltip(tip)}>{label}</span>
<div class="value">{@render children()}</div>

<style>
  .name {
    color: var(--kit-muted);
  }

  .value {
    min-width: 0;
    overflow-wrap: anywhere;
    white-space: pre-line;
  }
</style>
