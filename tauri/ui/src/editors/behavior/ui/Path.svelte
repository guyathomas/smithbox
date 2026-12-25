<!-- Over the properties of an object of a behavior: the nodes that lead to it. -->
<script lang="ts">
  import { t, tooltip } from '$lib/kit'
  import type { BehaviorSelected } from '../../../bindings/ed-havok/behavior_ui'

  let { selected, onshow }: { selected: BehaviorSelected; onshow: (object: number) => void } = $props()
</script>

{#if selected.path.length}
  <nav aria-label={t('HAVOK_BehaviorView_Path')}>
    {#if selected.before}<span class="muted">…</span>{/if}
    {#each selected.path as { object, name, label }, index (index)}
      {#if index}<span class="muted">›</span>{/if}
      <button type="button" class="kit-cut" {@attach tooltip(label)} onclick={() => onshow(object)}>{name}</button>
    {/each}
  </nav>
{/if}
{#if selected.heldBy}<div class="held">{selected.heldBy}</div>{/if}

<style>
  nav {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 0.2rem;
    align-items: center;
    padding: 0.3rem 0.5rem;
    border-bottom: 1px solid var(--kit-line);
  }

  button {
    max-width: 14rem;
    padding: 0.05rem 0.35rem;
    border: 0;
    border-radius: 2px;
    background: var(--ImGui_Button);
    color: var(--kit-text);
  }

  button:hover {
    background: var(--ImGui_ButtonHovered);
  }

  .muted,
  .held {
    color: var(--kit-muted);
  }

  .held {
    flex: none;
    padding: 0.3rem 0.5rem 0;
  }
</style>
