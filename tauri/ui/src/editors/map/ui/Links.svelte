<!-- A line for each thing that a section leads to. -->
<script lang="ts" module>
  export interface MapLink {
    id: string | number
    text: string
    alias?: string | null
    /** Something about it that isn't as it should be. */
    warning?: string
    tip?: string
    go: () => void
  }
</script>

<script lang="ts">
  import { Alias, Icon, tooltip } from '$lib/kit'

  const { links, label }: { links: MapLink[]; label: string } = $props()
</script>

<ul aria-label={label}>
  {#each links as { id, text, alias, warning, tip, go } (id)}
    <li>
      <button type="button" class="kit-cut" onclick={go} {@attach tooltip(tip)}>{text}</button>
      {#if alias}<Alias text={alias} mode="cut" />{/if}
      {#if warning}
        <span class="warning" role="note" aria-label={warning} {@attach tooltip(warning)}>
          <Icon name="ExclamationTriangle" />
        </span>
      {/if}
    </li>
  {/each}
</ul>

<style>
  ul {
    flex: none;
    max-height: 12rem;
    margin: 0;
    padding: 0;
    overflow: auto;
    list-style: none;
  }

  li {
    display: flex;
    gap: 0.4rem;
    align-items: center;
    min-width: 0;
  }

  button {
    flex: 0 1 auto;
    min-width: 0;
    padding: 0.1rem 0.3rem;
    border: 0;
    border-radius: 0.2rem;
    background: none;
    color: var(--kit-text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  button:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .warning {
    flex: none;
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
