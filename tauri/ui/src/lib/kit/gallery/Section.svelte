<script lang="ts">
  import type { Snippet } from 'svelte'

  let { title, children }: { title: string; children: Snippet } = $props()
</script>

<section aria-label={title}>
  <h2>{title}</h2>
  {@render children()}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    min-width: 0;
    padding: 0.6rem;
    border: 1px solid var(--kit-line);
    background: var(--ImGui_ChildBg);
  }

  h2 {
    margin: 0;
    color: var(--kit-muted);
    font-size: var(--kit-small);
    font-weight: 600;
  }
</style>
