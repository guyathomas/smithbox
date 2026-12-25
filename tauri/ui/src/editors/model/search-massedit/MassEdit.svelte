<!-- Finds objects and changes or deletes them all at once (`ModelMassEditTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { ErrorPanel, Progress, t, Tabs } from '$lib/kit'
  import { isOf, useModels } from '../ui/shared.svelte'
  import Edit from './Edit.svelte'
  import Find from './Find.svelte'
  import { formsOf, isSame } from './state.svelte'

  const { api, view } = useModels()
  const form = $derived(formsOf(api.id, view.view).massEdit)
  const job = $derived(form.job)

  let changed = $state(0)
  const answer = resource(
    async () => {
      void [job.round, changed]
      const of = { view: view.view }
      const [now, shown] = await Promise.all([api.call('model/mass-edit/state', of), api.call('model/view/state', of)])
      return { now, shown }
    },
    // Another view can have shown a model of these
    { outdated: (event) => event.kind === 'view-changed' && event.project === api.id && event.editor === 'model' },
  )
  const now = $derived(answer.value?.now)
  const shown = $derived(answer.value?.shown)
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

<p class="intro">{t('MODEL_MassEditTool_Hint')}</p>
<Tabs
  label={t('MODEL_MassEditTool_Header')}
  tabs={[
    { id: 'find', label: t('MODEL_MassEditTool_Tab_Find'), tip: t('MODEL_MassEditTool_Tab_Find_TT') },
    { id: 'edit', label: t('MODEL_MassEditTool_Tab_Edit'), tip: t('MODEL_MassEditTool_Tab_Edit_TT') },
  ]}
  bind:selected={() => form.tab, (tab) => (form.tab = tab as 'find' | 'edit')}
>
  {#snippet children(tab)}
    <div class="page">
      {#if job.running}
        <Progress
          value={job.info?.progress ?? null}
          label={t('MODEL_MassEditTool_Header')}
          message={job.info?.message}
          oncancel={() => job.cancel()}
        />
      {/if}
      {#if error}<ErrorPanel compact {error} />{/if}
      {#if now && shown}
        {#if tab === 'find'}
          <Find {form} {now} {isStale} {shown} {call} />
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

  .page :global(p) {
    margin: 0;
  }

  .page :global(.warning) {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
