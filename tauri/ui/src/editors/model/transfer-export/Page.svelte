<!-- A page of a tool: its sections one below the other. -->
<script lang="ts">
  import type { Snippet } from 'svelte'

  let { hint, children }: { hint?: string; children: Snippet } = $props()
</script>

<div class="page">
  {#if hint}<p>{hint}</p>{/if}
  {@render children()}
</div>

<style>
  .page {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  p {
    margin: 0;
    color: var(--kit-muted);
  }

  .page :global(p) {
    margin: 0;
  }

  .page :global(.warning) {
    color: var(--ImGui_Warning_Text_Color);
  }

  .page :global(.buttons) {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .page :global(.inputs) {
    display: grid;
    grid-template-columns: fit-content(40%) minmax(0, 1fr);
    align-items: center;
    gap: 0.3rem 0.5rem;
  }
</style>
