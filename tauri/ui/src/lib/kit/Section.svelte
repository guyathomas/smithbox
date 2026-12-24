<!-- A heading with what belongs to it, as `GUI.SimpleHeader`. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { tooltip } from './tooltip'

  interface Props {
    title: string
    tip?: string
    /** The last one of a page, whose list takes the space that is left. */
    fill?: boolean
    children: Snippet
  }

  let { title, tip, fill = false, children }: Props = $props()
</script>

<section class={{ fill }}>
  <h3><span {@attach tooltip(tip || undefined)}>{title}</span></h3>
  {@render children()}
</section>

<style>
  section {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 0.3rem;
    min-width: 0;
  }

  .fill {
    flex: 1 0 auto;
  }

  /* The list takes the room, not the search over it */
  .fill > :global([role='search']) {
    flex: none;
  }

  h3 {
    margin: 0;
    padding-bottom: 0.1rem;
    border-bottom: 1px solid var(--kit-line);
    font-size: inherit;
    font-weight: 600;
  }

  section :global(p) {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
