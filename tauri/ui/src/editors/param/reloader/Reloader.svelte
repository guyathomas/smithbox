<!-- Writes the params of the project into the running game (`ParamReloader.cs`). -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { LinkState } from '$lib/game-link'
  import { Button, ErrorPanel, t } from '$lib/kit'
  import { keyText, useView } from '$lib/shell'
  import Section from '../finders_compare/Section.svelte'
  import { panelOutdated } from '../ui_shell_lists/shared'
  import { keptOf } from './state.svelte'

  const api = useProject()
  const view = useView()
  const kept = keptOf(api)
  const panel = resource(() => api.call('param/reloader/panel', { view: view.view }), {
    outdated: panelOutdated(api.id, () => view.view),
  })

  const running = $derived(kept.busy && t('PARAM_Tools_Reloader_Running'))
  const disabled = $derived(panel.value ? (panel.value.unavailable ?? running) : true)
  const reload = (all: boolean) => void kept.reload(view.view, all).catch(() => {})
</script>

<div class="page">
  {#if panel.error}
    <ErrorPanel error={panel.error} onretry={panel.refresh} />
  {:else if panel.value}
    <p class="hint">{t('PARAM_Tools_Reloader_Hint')}</p>
    <LinkState />
    <Section title={t('PARAM_Tools_Reloader_Header_Actions')}>
      <div class="buttons">
        <Button
          disabled={disabled || (panel.value.param === null && t('PARAM_Tools_Reloader_No_Param_Selected'))}
          onclick={() => reload(false)}
          tip={t('PARAM_Tools_Reloader_Action_Reload_Individual_TT', keyText('ParamEditor_Reload_Selected_Param'))}
        >
          {t('PARAM_Tools_Reloader_Action_Reload_Individual')}
        </Button>
        <Button
          {disabled}
          onclick={() => reload(true)}
          tip={t('PARAM_Tools_Reloader_Action_Reload_All_TT', keyText('ParamEditor_Reload_All_Params'))}
        >
          {t('PARAM_Tools_Reloader_Action_Reload_All')}
        </Button>
      </div>
      <div class="outcome kit-selectable" role="status">
        {#if running}<p>{running}</p>{/if}
        {#if kept.reloaded}
          {const { params, fields, problems } = $derived(kept.reloaded)}
          {#if params}<p>{t('PARAM_Tools_Reloader_Result', params, fields)}</p>{/if}
          <!-- Nothing here has an ID, and the list never changes -->
          {#each problems as problem, index (index)}<p class="warning">{problem}</p>{/each}
        {/if}
      </div>
      {#if kept.failed}<ErrorPanel compact error={kept.failed} />{/if}
    </Section>
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  p {
    margin: 0;
    white-space: pre-line;
  }

  .hint {
    color: var(--kit-muted);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .buttons > :global(*) {
    flex: 1 0 auto;
  }

  .outcome {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .outcome:empty {
    display: none;
  }

  .warning {
    color: var(--kit-warning);
  }
</style>
