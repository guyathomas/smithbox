<!-- Finds values, fields or groups and changes, copies or deletes them all at once (`GparamMassEditTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { ErrorPanel, Progress, t, Tabs } from '$lib/kit'
  import { panelOutdated, useGparam } from '../ui/shared.svelte'
  import Edit from './Edit.svelte'
  import Find from './Find.svelte'
  import { formsOf, isSame } from './state.svelte'

  const gparam = useGparam()
  const { api, view } = gparam
  const form = $derived(formsOf(api.id, view.view).massEdit)
  const job = $derived(form.job)

  let changed = $state(0)
  const answer = resource(
    () => {
      void [job.round, changed]
      return api.call('gparam/mass-edit/state', { view: view.view })
    },
    { outdated: (event) => event.kind === 'view-changed' && panelOutdated(api.id, () => view.view)(event, null) },
  )
  const now = $derived(answer.value)
  const isStale = $derived(!!now?.found && (now.found.stale || !isSame(now.found.query, form.query)))

  let failure = $state.raw<unknown>()
  /** For what is done at once. Then the state is asked for again. */
  async function call(act: () => Promise<unknown>) {
    failure = undefined
    try {
      await act()
    } catch (reason) {
      failure = reason
    }
    changed++
  }
  const error = $derived(failure ?? job.error ?? answer.error)
</script>

<p class="intro">{t('GPARAM_MassEditTool_Hint')}</p>
<Tabs
  label={t('GPARAM_MassEditTool_Header')}
  tabs={[
    { id: 'find', label: t('GPARAM_MassEditTool_Tab_Find'), tip: t('GPARAM_MassEditTool_Tab_Find_TT') },
    { id: 'edit', label: t('GPARAM_MassEditTool_Tab_Edit'), tip: t('GPARAM_MassEditTool_Tab_Edit_TT') },
  ]}
  bind:selected={() => form.tab, (tab) => (form.tab = tab as 'find' | 'edit')}
>
  {#snippet children(tab)}
    <div class="page">
      {#if job.running}
        <Progress
          value={job.info?.progress ?? null}
          label={t('GPARAM_MassEditTool_Header')}
          message={job.info?.message}
          oncancel={() => job.cancel()}
        />
      {/if}
      {#if error}<ErrorPanel compact {error} />{/if}
      {#if now && gparam.panel}
        {#if tab === 'find'}
          <Find {form} {now} {isStale} panel={gparam.panel} {call} />
        {:else}
          <Edit {form} {now} {isStale} {call} />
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
</style>
