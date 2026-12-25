<!-- Finds events or animations and changes, deletes, adds to or copies them all at once (`Tools/MassEdit/`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { ErrorPanel, Progress, t, Tabs } from '$lib/kit'
  import { useTimeActs } from '../../ui/shared.svelte'
  import { formsOf } from '../state.svelte'
  import Edit from './Edit.svelte'
  import Find from './Find.svelte'

  const timeActs = useTimeActs()
  const { api, view } = timeActs
  const form = $derived(formsOf(api.id, view.view).massEdit)
  const { job, work, planner } = $derived(form)

  let cleared = $state(0)
  const answer = resource(
    async () => {
      void [job.round, work.round, planner.round, cleared]
      // Which plan it has. While one is made it has none
      const about = planner.running ? '' : form.asked
      return { about, found: await api.call('tae/found/state', { view: view.view, finder: 'MassEdit' }) }
    },
    {
      // It grows while it is searched, and gets old when something else is selected
      outdated: (event) =>
        (event.kind === 'task' && event.project === api.id && event.command === 'tae/mass-edit/find') ||
        (event.kind === 'view-changed' &&
          event.project === api.id &&
          event.editor === 'tae' &&
          event.view === view.view),
    },
  )
  const found = $derived(answer.value?.found ?? null)
  const isStale = $derived(!!found && (found.isStale || JSON.stringify(form.inputs) !== form.found))
  const error = $derived(job.error ?? work.error ?? answer.error)

  async function clear() {
    form.clear()
    job.cancel()
    job.error = work.error = undefined
    await api.call('tae/found/clear', { view: view.view, finder: 'MassEdit' })
    cleared++
  }
</script>

<p class="intro">{t('TAE_MassEditTool_Hint')}</p>
<Tabs
  label={t('TAE_MassEditTool_Header')}
  tabs={[
    { id: 'find', label: t('TAE_MassEditTool_Tab_Find'), tip: t('TAE_MassEditTool_Tab_Find_TT') },
    { id: 'edit', label: t('TAE_MassEditTool_Tab_Edit'), tip: t('TAE_MassEditTool_Tab_Edit_TT') },
  ]}
  bind:selected={() => form.tab, (tab) => (form.tab = tab as 'find' | 'edit')}
>
  {#snippet children(tab)}
    <div class="page">
      {#if job.running || work.running}
        {const running = $derived(job.running ? job : work)}
        {const doing = $derived(running.info?.message)}
        <Progress
          value={running.info?.progress ?? null}
          label={t('TAE_MassEditTool_Progress_Header')}
          message={doing && (job.running ? t('TAE_MassEditTool_Finding', doing) : doing)}
          oncancel={() => running.cancel()}
        />
      {/if}
      {#if error}<ErrorPanel compact {error} />{/if}
      {#if timeActs.panel && answer.value}
        {#if tab === 'find'}
          <Find {form} {found} {isStale} panel={timeActs.panel} {clear} />
        {:else}
          <Edit {form} {found} {isStale} about={answer.value.about} source={timeActs.panel.source} />
        {/if}
      {/if}
    </div>
  {/snippet}
</Tabs>

<style>
  .intro {
    margin: 0.4rem;
    color: var(--kit-muted);
  }

  .page {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  .page :global(.warning) {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
