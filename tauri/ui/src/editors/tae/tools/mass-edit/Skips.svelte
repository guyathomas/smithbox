<!-- The matches that an edit leaves out, by why. -->
<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity'
  import { resource, useProject } from '$lib/api'
  import { Button, t } from '$lib/kit'
  import { useView } from '$lib/shell'
  import { run } from '../../ui/shared.svelte'

  /** `about` says of which plan. */
  let { count, about }: { count: number; about: string } = $props()

  const api = useProject()
  const view = useView()
  const groups = resource(() => {
    void about
    return api.call('tae/mass-edit/skips', { view: view.view })
  })
  const opened = new SvelteSet<string>()
  const show = (found: number) =>
    run(api.startTask('tae/found/show', { view: view.view, finder: 'MassEdit', found }).done)
</script>

<p class="warning">{t('TAE_MassEditTool_Changes_Skipped', count)}</p>
{#each groups.value ?? [] as { reason, count, first } (reason)}
  {const isOpen = $derived(opened.has(reason))}
  <div class="group">
    <Button
      plain
      icon={isOpen ? 'CaretDown' : 'CaretRight'}
      aria-expanded={isOpen}
      onclick={() => void (opened.delete(reason) || opened.add(reason))}
    >
      {reason ? `${reason} (${count})` : t('TAE_MassEditTool_Changes_Skipped_More', count)}
    </Button>
    {#if isOpen}
      <ul>
        {#each first as { found, label } (found)}
          <li><button type="button" class="kit-cut" onclick={() => show(found)}>{label}</button></li>
        {/each}
        {#if count > first.length}
          <li class="more">{t('TAE_MassEditTool_Changes_Skipped_More', count - first.length)}</li>
        {/if}
      </ul>
    {/if}
  </div>
{/each}

<style>
  /* A reason can be longer than the tool is wide */
  .group > :global(button) {
    max-width: 100%;
    height: auto;
    text-align: start;
    white-space: normal;
  }

  ul {
    max-height: 14rem;
    margin: 0;
    padding: 0 0 0 1.4rem;
    overflow-y: auto;
    list-style: none;
  }

  button {
    display: block;
    width: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    white-space: pre;
  }

  button:hover {
    background: var(--ImGui_Input_Background_Hover);
  }

  .more {
    color: var(--kit-muted);
  }
</style>
