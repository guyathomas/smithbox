<!-- A part of a panel under a heading. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { tooltip } from '$lib/kit'

  interface Props {
    title: string
    tip?: string
    children: Snippet
  }

  let { title, tip, children }: Props = $props()
</script>

<section aria-label={title}>
  <h3><span {@attach tooltip(tip)}>{title}</span></h3>
  {@render children()}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  h3 {
    margin: 0;
    border-bottom: 1px solid var(--kit-line);
    padding-bottom: 0.15rem;
    font-size: inherit;
    font-weight: 600;
  }
</style>
