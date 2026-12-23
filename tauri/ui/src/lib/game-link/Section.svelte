<!-- A part of a tool under its heading, as GUI.SimpleHeader. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { tooltip } from '$lib/kit'

  let { title, tip, children }: { title: string; tip?: string; children: Snippet } = $props()
</script>

<section aria-label={title}>
  <h3 {@attach tooltip(tip || undefined)}>{title}</h3>
  {@render children()}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--kit-gap);
  }

  h3 {
    margin: 0;
    padding: 0.15rem 0.5rem;
    border: 1px solid var(--kit-line);
    font: inherit;
  }
</style>
