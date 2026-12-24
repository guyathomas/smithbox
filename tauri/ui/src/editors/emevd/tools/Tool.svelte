<!-- The frame of a tool: what it is for, and its parts below each other. -->
<script lang="ts">
  import type { Snippet } from 'svelte'

  let { hint, children }: { hint: string; children: Snippet } = $props()
</script>

<div class="tool">
  <p>{hint}</p>
  {@render children()}
</div>

<style>
  .tool {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    min-width: 0;
    padding: 0.4rem;
  }

  .tool :global(p) {
    margin: 0;
  }
</style>
