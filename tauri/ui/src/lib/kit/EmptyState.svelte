<!-- In place of content that can't be shown yet: what is missing and what to do. -->
<script lang="ts">
  import type { Snippet } from 'svelte'

  let {
    title,
    text,
    children,
  }: {
    title: string
    text?: string
    /** The buttons that do it. */
    children?: Snippet
  } = $props()
</script>

<div class="state">
  <strong>{title}</strong>
  {#if text}<p>{text}</p>{/if}
  {#if children}<div class="buttons">{@render children()}</div>{/if}
</div>

<style>
  .state {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.4rem;
    padding: 1.2rem;
    text-align: center;
  }

  strong {
    color: var(--ImGui_AliasName_Text);
    font-weight: 600;
  }

  p {
    max-width: 34rem;
    margin: 0;
    white-space: pre-line;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 0.4rem;
    margin-top: 0.4rem;
  }
</style>
