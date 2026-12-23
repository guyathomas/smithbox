<!-- Boxes for what the user must not miss: a loud line of the log, and files that weren't saved. One at a time. -->
<script lang="ts">
  import { Dialog, ErrorPanel, t } from '$lib/kit'
  import { loud } from './log.svelte'
  import { settings, unsaved } from './shell.svelte'
  import { prompt } from './unsaved.svelte'

  $effect(() => {
    if (loud.length && !settings.Logger_Enable_Log_Popups) loud.length = 0
  })

  const failed = $derived(unsaved.failed.length > 0 || unsaved.error !== undefined)
  const line = $derived(settings.Logger_Enable_Log_Popups ? loud[0] : undefined)

  function done() {
    unsaved.failed = []
    unsaved.error = undefined
  }
</script>

<Dialog bind:open={() => failed && !prompt.action, (open) => !open && done()} title={t('SHELL_Save_Failed')} width={40}>
  {#if unsaved.error !== undefined}
    <ErrorPanel error={unsaved.error} />
  {:else}
    <p>{t('SHELL_Save_Failed_Text')}</p>
    {#each unsaved.failed as file (file.name)}<ErrorPanel error={file.error} title={file.name} />{/each}
  {/if}
</Dialog>

<Dialog
  bind:open={() => line !== undefined && !failed && !prompt.action, (open) => !open && void loud.shift()}
  title={t(line ? `SHELL_Level_${line.level}` : '')}
  width={40}
>
  {#if line}
    <p class="kit-selectable">{line.text}</p>
    {#if line.details}
      <details>
        <summary>{t('KIT_Details')}</summary>
        <pre class="kit-selectable">{line.details}</pre>
      </details>
    {/if}
  {/if}
</Dialog>

<style>
  p {
    margin: 0 0 0.6rem;
    overflow-wrap: anywhere;
    white-space: pre-line;
  }

  pre {
    max-height: 20rem;
    margin: 0.4rem 0 0;
    overflow: auto;
    font: var(--kit-small) / 1.4 var(--kit-mono);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
