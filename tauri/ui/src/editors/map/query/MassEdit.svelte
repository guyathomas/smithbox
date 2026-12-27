<!-- Finds objects and changes or deletes them all at once (`MsbMassEditTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { ErrorPanel, Progress, t, Tabs } from '$lib/kit'
  import { isOf, useMaps } from '../ui/shared.svelte'
  import Edit from './Edit.svelte'
  import Find from './Find.svelte'
  import { formsOf, isSame } from './state.svelte'

  const { api, view } = useMaps()
  const form = $derived(formsOf(api.id, view.view).massEdit)
  const job = $derived(form.job)

  let changed = $state(0)
  const answer = resource(
    async () => {
      void [job.round, changed]
      const [now, unavailable] = await Promise.all([
        api.call('map/mass-edit/state', { view: view.view }),
        api.call('map/query/unavailable', { view: view.view, scope: form.scope }),
      ])
      return { now, unavailable: unavailable ?? undefined }
    },
    // Another view can have loaded a map of these
    { outdated: (event) => isOf(event, api.id) || (event.kind === 'doc-changed' && event.project === api.id) },
  )
  const now = $derived(answer.value?.now)
  const isStale = $derived(
    !!now?.found && (now.found.stale || now.found.scope !== form.scope || !isSame(now.found.filter, form.filter)),
  )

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

<p class="intro">{t('MAP_MassEditTool_Hint')}</p>
<Tabs
  label={t('MAP_MassEditTool_Header')}
  tabs={[
    { id: 'find', label: t('MAP_MassEditTool_Tab_Find'), tip: t('MAP_MassEditTool_Tab_Find_TT') },
    { id: 'edit', label: t('MAP_MassEditTool_Tab_Edit'), tip: t('MAP_MassEditTool_Tab_Edit_TT') },
  ]}
  bind:selected={() => form.tab, (tab) => (form.tab = tab as 'find' | 'edit')}
>
  {#snippet children(tab)}
    <div class="page">
      {#if job.running}
        <Progress
          value={job.info?.progress ?? null}
          label={t('MAP_MassEditTool_Header')}
          message={job.info?.message}
          oncancel={() => job.cancel()}
        />
      {/if}
      {#if error}<ErrorPanel compact {error} />{/if}
      {#if now}
        {#if tab === 'find'}
          <Find {form} {now} {isStale} unavailable={answer.value?.unavailable} {call} />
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
